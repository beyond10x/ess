//! `cargo xtask perf`: synthesis time and memory of an `ess` binary over a fixed set of inputs.
//!
//! `perf synth --ess <binary>` runs `ess verify conform synthesize` over every input of
//! `perf/benchmarks.yaml`, one at a time, and writes one JSON record: per input the wall time,
//! CPU time, peak resident memory, scenario and refusal counts and the suite's digest, beside the
//! binary's version, commit and digest and the host's CPU count and load. `--record` appends it to
//! `perf/synthesis.jsonl`, the history a release adds one line to. `perf synth --compare <old>
//! <new>` holds a record to an earlier one under the thresholds of each input's set and fails on a
//! regression. `perf releases` names the releases the CI lane measures beside the commit under
//! test. The design is `docs/design/performance-tracking.md`.
//!
//! Each synthesis runs under a child of this command (`perf child`), so its peak memory is that
//! child's own `RUSAGE_CHILDREN`: the one process it waited for. A measurement is not a test; it
//! takes minutes and runs outside the test step.

use anyhow::{anyhow, bail, Context, Result};
use clap::{Args as ClapArgs, Subcommand};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The benchmark set, relative to the workspace root.
pub const MANIFEST: &str = "perf/benchmarks.yaml";

/// The committed history: one record per line, one line per release.
pub const HISTORY: &str = "perf/synthesis.jsonl";

/// The format of a record.
pub const FORMAT: &str = "ess-perf/1";

/// The format of the benchmark set.
pub const MANIFEST_FORMAT: &str = "ess-perf-benchmarks/1";

/// A run capped from a floor record may take this many times the floor's wall time.
pub const CAP_FACTOR: f64 = 3.0;

/// The least cap a floor record gives, in seconds.
pub const CAP_MIN_SECONDS: u64 = 120;

/// What `cargo xtask perf` does.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Measure an `ess` binary over the benchmark set, or compare two records.
    Synth(SynthArgs),
    /// Print `floors=<versions>` and `baseline=<version>`: the releases the CI lane measures
    /// beside the commit under test. The baseline is the newest version tag merged into `HEAD^1`,
    /// the first parent of the commit under test; with `--published <file>`, the newest of those
    /// the file lists, one tag a line, so a tag whose release was never published is passed over.
    Releases(ReleasesArgs),
    /// Run one command, kill it at a time or memory cap, and print its usage as JSON.
    #[command(hide = true)]
    Child(ChildArgs),
}

/// `cargo xtask perf synth`.
#[derive(Debug, ClapArgs)]
pub struct SynthArgs {
    /// The `ess` binary to measure: a release build.
    #[arg(long, required_unless_present = "compare")]
    pub ess: Option<PathBuf>,
    /// The inputs of one set (`neutral` or `gate`); all of them when absent.
    #[arg(long)]
    pub set: Option<String>,
    /// Only the inputs of these names.
    #[arg(long)]
    pub only: Vec<String>,
    /// Only the inputs whose floor is this release.
    #[arg(long)]
    pub floor_of: Option<String>,
    /// The record file to write; `target/perf/<version>-<unix time>.json` when absent.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Append the record to `perf/synthesis.jsonl`.
    #[arg(long)]
    pub record: bool,
    /// The commit the binary was built from; this tree's `HEAD` when the binary lies inside it.
    #[arg(long)]
    pub commit: Option<String>,
    /// A label for a record that is not a release's own, such as `head`.
    #[arg(long)]
    pub label: Option<String>,
    /// Seconds after which a synthesis is killed and recorded as `timeout`.
    #[arg(long, default_value_t = 900)]
    pub cap: u64,
    /// Records whose wall time caps each input instead: `CAP_FACTOR` times it, at least
    /// `CAP_MIN_SECONDS`.
    #[arg(long)]
    pub cap_from: Vec<PathBuf>,
    /// Resident memory, in MiB, at which a synthesis is killed and recorded as `memory`.
    #[arg(long, default_value_t = 12_288)]
    pub memory_cap: u64,
    /// `<repository name>=<directory>`: a checkout of a pinned repository to read instead of
    /// fetching one; its `HEAD` must be the pinned commit and its tree clean.
    #[arg(long)]
    pub source: Vec<String>,
    /// Compare two records instead of measuring: `<file>` or `<file>@<label or version>`, the
    /// last record of the file that matches.
    #[arg(long, num_args = 2, value_names = ["OLD", "NEW"])]
    pub compare: Option<Vec<String>>,
    /// With `--compare`: records of each gate input's floor release.
    #[arg(long, requires = "compare")]
    pub floor: Vec<String>,
    /// With `--compare`: fail when a suite's digest changed.
    #[arg(long, requires = "compare")]
    pub same_suites: bool,
}

/// `cargo xtask perf releases`.
#[derive(Debug, ClapArgs)]
pub struct ReleasesArgs {
    /// A file of the tags whose release is published, one a line.
    #[arg(long)]
    pub published: Option<PathBuf>,
}

/// `cargo xtask perf child`.
#[derive(Debug, ClapArgs)]
pub struct ChildArgs {
    /// Seconds before the command is killed.
    #[arg(long)]
    pub cap: u64,
    /// Resident MiB at which the command is killed.
    #[arg(long)]
    pub memory_cap: u64,
    /// The file the command's output goes to.
    #[arg(long)]
    pub log: PathBuf,
    /// The directory the command runs in.
    #[arg(long)]
    pub directory: PathBuf,
    /// The command and its arguments.
    #[arg(last = true, required = true)]
    pub command: Vec<String>,
}

/// The benchmark set.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// [`MANIFEST_FORMAT`].
    pub format: String,
    /// `--jobs` for every synthesis.
    pub jobs: usize,
    /// The thresholds of each set.
    pub sets: BTreeMap<String, Thresholds>,
    /// The inputs, each once.
    pub inputs: Vec<Input>,
}

/// When a comparison fails, for the inputs of one set.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Thresholds {
    /// Fail when the time per scenario grows by more than this factor.
    pub time_ratio: f64,
    /// Fail when the wall time grows by more than this many seconds, whatever the factor.
    #[serde(default)]
    pub time_slack_seconds: Option<f64>,
    /// Fail when the peak memory grows by more than this factor.
    pub memory_ratio: f64,
    /// A time factor counts only where the wall time grew by more than this many seconds.
    pub noise_seconds: f64,
    /// A memory factor counts only where the peak grew by more than this many MiB.
    pub noise_mib: f64,
    /// Fail when the time per scenario is more than this factor of the input's floor release's.
    #[serde(default)]
    pub floor_ratio: Option<f64>,
}

/// One input of the benchmark set.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// A name, unique in the set.
    pub name: String,
    /// The set it belongs to, a key of [`Manifest::sets`].
    pub set: String,
    /// `--path`: relative to the workspace root, or to the repository's checkout.
    pub path: String,
    /// `--scenarios`, relative like `path`.
    #[serde(default)]
    pub scenarios: Option<String>,
    /// Further arguments of `ess verify conform synthesize`.
    #[serde(default)]
    pub arguments: Vec<String>,
    /// A public Git repository the input is read from, fetched at `commit`.
    #[serde(default)]
    pub repository: Option<String>,
    /// The pinned commit of `repository`.
    #[serde(default)]
    pub commit: Option<String>,
    /// The oldest release the input is held to by [`Thresholds::floor_ratio`].
    #[serde(default)]
    pub floor: Option<String>,
    /// An open story of the planning store for a regression this input carries: its floor is
    /// reported and not held, and a synthesis that stops where the last release's stopped too is
    /// equal rather than failed.
    #[serde(default)]
    pub known_regression: Option<String>,
}

impl Input {
    /// The repository's last path segment, the name `--source` uses.
    fn repository_name(&self) -> Option<&str> {
        self.repository
            .as_deref()
            .map(|url| url.trim_end_matches('/').trim_end_matches(".git"))
            .and_then(|url| url.rsplit('/').next())
    }
}

/// One record: one binary over the inputs it was run on.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// [`FORMAT`].
    pub format: String,
    /// The binary measured.
    pub ess: Binary,
    /// Absent on a release's own record; `head`, for example, otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Where it was measured.
    pub host: Host,
    /// Seconds since the Unix epoch when the run started.
    pub unix_time: u64,
    /// `--jobs` of every synthesis.
    pub jobs: usize,
    /// Per input, by name.
    pub inputs: Vec<Measured>,
}

/// The binary a record measured.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Binary {
    /// What `ess --version` prints after `ess `.
    pub version: String,
    /// The commit it was built from, where known.
    pub commit: Option<String>,
    /// SHA-256 of the binary.
    pub sha256: String,
}

/// The host a record was measured on.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Host {
    /// `std::thread::available_parallelism`.
    pub cpus: usize,
    /// `std::env::consts::OS`.
    pub os: String,
    /// The 1, 5 and 15 minute load averages before the first input.
    pub load_before: Option<[f64; 3]>,
    /// The same after the last input.
    pub load_after: Option<[f64; 3]>,
}

/// How one synthesis ended.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// It wrote a suite.
    Ok,
    /// It exited unsuccessfully.
    Failed,
    /// It was killed at the time cap.
    Timeout,
    /// It was killed at the memory cap.
    Memory,
}

/// One input measured.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Measured {
    /// The input's name.
    pub name: String,
    /// Its set.
    pub set: String,
    /// What was read: the SHA-256 over the input's files, or `<repository>@<commit>:<path>`.
    pub source: String,
    /// How it ended.
    pub status: Status,
    /// The cap it ran under, in seconds.
    pub cap_seconds: u64,
    /// Wall time, in seconds.
    pub wall_seconds: f64,
    /// User CPU time, in seconds.
    pub user_seconds: f64,
    /// System CPU time, in seconds.
    pub system_seconds: f64,
    /// Peak resident memory, in MiB.
    pub peak_mib: f64,
    /// Scenarios in the suite.
    pub scenarios: Option<u64>,
    /// Authored scenarios among them, as `ess` reports.
    pub authored: Option<u64>,
    /// Refusals, as `ess` reports.
    pub refusals: Option<u64>,
    /// Wall milliseconds per scenario.
    pub ms_per_scenario: Option<f64>,
    /// SHA-256 of the suite file.
    pub suite_sha256: Option<String>,
    /// The last line `ess` printed, where it did not write a suite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// What a `perf child` prints.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Usage {
    status: Status,
    exit: Option<i32>,
    wall_seconds: f64,
    user_seconds: f64,
    system_seconds: f64,
    peak_kib: u64,
}

/// Runs `cargo xtask perf <command>`. The workspace is the working directory when it holds
/// [`MANIFEST`], so a copied `ess-xtask` binary measures the tree it is started in; otherwise the
/// one this binary was built from.
pub fn run(built: &Path, command: &Command) -> Result<String> {
    let here = std::env::current_dir()
        .ok()
        .filter(|here| here.join(MANIFEST).is_file());
    let root = here.as_deref().unwrap_or(built);
    match command {
        Command::Synth(args) => match &args.compare {
            Some(pair) => {
                let manifest = read_manifest(root)?;
                let old = read_record(root, &pair[0])?;
                let new = read_record(root, &pair[1])?;
                let floors = args
                    .floor
                    .iter()
                    .map(|selector| read_record(root, selector))
                    .collect::<Result<Vec<_>>>()?;
                let outcome = compare(&manifest, &old, &new, &floors, args.same_suites);
                if outcome.failures.is_empty() {
                    Ok(outcome.report)
                } else {
                    bail!(
                        "{}\n{} regression(s):\n  {}",
                        outcome.report,
                        outcome.failures.len(),
                        outcome.failures.join("\n  ")
                    )
                }
            }
            None => synth(root, args),
        },
        Command::Releases(args) => releases(root, args),
        Command::Child(args) => child(args),
    }
}

/// Reads and checks `perf/benchmarks.yaml`.
pub fn read_manifest(root: &Path) -> Result<Manifest> {
    let path = root.join(MANIFEST);
    let text =
        fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
    let manifest: Manifest =
        ess_yaml::from_str(&text).with_context(|| format!("{} does not parse", path.display()))?;
    check_manifest(&manifest)?;
    for input in &manifest.inputs {
        if let Some(id) = &input.known_regression {
            check_known_regression(input, story_text(root, id).as_deref())?;
        }
    }
    Ok(manifest)
}

/// The planning store, relative to the workspace root.
const STORE: &str = ".engineering/planning";

/// Story statuses after which a known regression is no longer an exception.
const CLOSED: [&str; 4] = ["implemented", "archived", "rejected", "superseded"];

/// The file of story `id` in the planning store, when there is one.
fn story_text(root: &Path, id: &str) -> Option<String> {
    let slug = id.strip_prefix("story:")?;
    if slug.is_empty()
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return None;
    }
    fs::read_to_string(root.join(STORE).join("story").join(format!("{slug}.md"))).ok()
}

/// Refuses a known regression whose story `story` (its file, when the store has it) is missing or
/// closed, so the exception goes when the story ships.
fn check_known_regression(input: &Input, story: Option<&str>) -> Result<()> {
    let Some(id) = &input.known_regression else {
        return Ok(());
    };
    let front = story
        .and_then(|text| text.strip_prefix("---\n"))
        .and_then(|rest| rest.split_once("\n---"))
        .map_or("", |(front, _)| front);
    let field = |key: &str| {
        front
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .map(str::trim)
    };
    if field("id:") != Some(id.as_str()) {
        bail!(
            "{MANIFEST}: input `{}` names known regression `{id}`, which is no story of the planning store",
            input.name
        );
    }
    match field("status:") {
        Some(status) if CLOSED.contains(&status) => bail!(
            "{MANIFEST}: input `{}` names known regression `{id}`, whose story is {status}: remove the exception",
            input.name
        ),
        Some(_) => Ok(()),
        None => bail!(
            "{MANIFEST}: input `{}` names known regression `{id}`, whose story has no status",
            input.name
        ),
    }
}

/// Refuses a manifest whose format, names, sets or pins are wrong.
pub fn check_manifest(manifest: &Manifest) -> Result<()> {
    if manifest.format != MANIFEST_FORMAT {
        bail!(
            "{MANIFEST}: format `{}`, not `{MANIFEST_FORMAT}`",
            manifest.format
        );
    }
    let mut names = BTreeSet::new();
    for input in &manifest.inputs {
        if !names.insert(input.name.as_str()) {
            bail!("{MANIFEST}: input `{}` is named twice", input.name);
        }
        let Some(thresholds) = manifest.sets.get(&input.set) else {
            bail!(
                "{MANIFEST}: input `{}` names set `{}`, which has no thresholds",
                input.name,
                input.set
            );
        };
        if input.repository.is_some() != input.commit.is_some() {
            bail!("{MANIFEST}: input `{}` names a repository without a commit or a commit without a repository", input.name);
        }
        if let Some(commit) = &input.commit {
            if commit.len() != 40 || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                bail!(
                    "{MANIFEST}: input `{}` pins `{commit}`, not a full commit",
                    input.name
                );
            }
        }
        if input.floor.is_some() != thresholds.floor_ratio.is_some() {
            bail!(
                "{MANIFEST}: input `{}` and its set `{}` disagree on a floor",
                input.name,
                input.set
            );
        }
    }
    Ok(())
}

/// The inputs `args` selects.
fn selected<'a>(manifest: &'a Manifest, args: &SynthArgs) -> Result<Vec<&'a Input>> {
    let unknown: Vec<&String> = args
        .only
        .iter()
        .filter(|name| !manifest.inputs.iter().any(|input| &&input.name == name))
        .collect();
    if !unknown.is_empty() {
        bail!("no input is named {unknown:?}");
    }
    if let Some(set) = &args.set {
        if !manifest.sets.contains_key(set) {
            bail!("no set is named `{set}`");
        }
    }
    let inputs: Vec<&Input> = manifest
        .inputs
        .iter()
        .filter(|input| args.set.as_ref().is_none_or(|set| &input.set == set))
        .filter(|input| args.only.is_empty() || args.only.contains(&input.name))
        .filter(|input| {
            args.floor_of
                .as_ref()
                .is_none_or(|floor| input.floor.as_ref() == Some(floor))
        })
        .collect();
    if inputs.is_empty() {
        bail!("the selection holds no input");
    }
    Ok(inputs)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// SHA-256 over every file under `path` (or of `path`), each as its path relative to `path`, a
/// newline, its length and its bytes, in path order.
pub fn tree_digest(path: &Path) -> Result<String> {
    let mut files = Vec::new();
    collect_files(path, path, &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    for (relative, file) in files {
        let bytes = fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?;
        hasher.update(relative.as_bytes());
        hasher.update(b"\n");
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hex(&hasher.finalize()))
}

/// Every file under `path`, with its path relative to `base`; a file `base` itself is named by
/// the empty path, so renaming a single-file input keeps its digest.
fn collect_files(base: &Path, path: &Path, files: &mut Vec<(String, PathBuf)>) -> Result<()> {
    let metadata = fs::metadata(path).with_context(|| format!("cannot read {}", path.display()))?;
    if metadata.is_file() {
        let relative = path
            .strip_prefix(base)
            .unwrap_or(path)
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        files.push((relative, path.to_path_buf()));
        return Ok(());
    }
    for entry in fs::read_dir(path).with_context(|| format!("cannot list {}", path.display()))? {
        collect_files(base, &entry?.path(), files)?;
    }
    Ok(())
}

fn git(directory: &Path, args: &[&str]) -> Result<String> {
    let output = Process::new("git")
        .args(args)
        .current_dir(directory)
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("cannot run git {}", args.join(" ")))?;
    if !output.status.success() {
        bail!(
            "git {} in {} failed: {}",
            args.join(" "),
            directory.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The checkout of `input`'s repository at its commit: a `--source` directory, or one fetched
/// into `target/perf/sources/`.
fn checkout(root: &Path, input: &Input, sources: &BTreeMap<String, PathBuf>) -> Result<PathBuf> {
    let (Some(url), Some(commit), Some(name)) =
        (&input.repository, &input.commit, input.repository_name())
    else {
        return Ok(root.to_path_buf());
    };
    if let Some(directory) = sources.get(name) {
        let head = git(directory, &["rev-parse", "HEAD"])?;
        if &head != commit {
            bail!(
                "--source {name}={}: HEAD is {head}, the set pins {commit}",
                directory.display()
            );
        }
        let status = git(
            directory,
            &["status", "--porcelain", "--untracked-files=no"],
        )?;
        if !status.is_empty() {
            bail!(
                "--source {name}={}: the tree has changes:\n{status}",
                directory.display()
            );
        }
        return Ok(directory.clone());
    }
    let directory = root
        .join("target/perf/sources")
        .join(format!("{name}-{}", &commit[..12]));
    if directory.join(".git").is_dir()
        && git(&directory, &["rev-parse", "HEAD"]).is_ok_and(|head| &head == commit)
    {
        return Ok(directory);
    }
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory)?;
    git(&directory, &["init", "--quiet"])?;
    git(
        &directory,
        &[
            "fetch",
            "--quiet",
            "--depth",
            "1",
            url.as_str(),
            commit.as_str(),
        ],
    )?;
    git(
        &directory,
        &["checkout", "--quiet", "--detach", "FETCH_HEAD"],
    )?;
    Ok(directory)
}

fn load() -> Option<[f64; 3]> {
    let text = fs::read_to_string("/proc/loadavg").ok()?;
    let mut fields = text.split_whitespace().map(str::parse::<f64>);
    Some([
        fields.next()?.ok()?,
        fields.next()?.ok()?,
        fields.next()?.ok()?,
    ])
}

fn host(load_before: Option<[f64; 3]>) -> Host {
    Host {
        cpus: std::thread::available_parallelism().map_or(0, std::num::NonZeroUsize::get),
        os: std::env::consts::OS.to_owned(),
        load_before,
        load_after: None,
    }
}

/// `value` rounded to `places` decimals, so a record diffs by what was measured.
fn round(value: f64, places: i32) -> f64 {
    let scale = 10_f64.powi(places);
    (value * scale).round() / scale
}

/// The counts in `ess`'s summary line, `N scenario(s) (A authored), R refusal(s), …`.
pub fn summary_counts(log: &str) -> (Option<u64>, Option<u64>) {
    let Some(line) = log
        .lines()
        .rev()
        .find(|line| line.contains(" scenario(s) ("))
    else {
        return (None, None);
    };
    let number_before = |marker: &str| {
        line.find(marker).and_then(|at| {
            line[..at]
                .rsplit(|character: char| !character.is_ascii_digit())
                .next()
                .and_then(|digits| digits.parse().ok())
        })
    };
    (number_before(" authored)"), number_before(" refusal(s)"))
}

fn binary(root: &Path, ess: &Path, commit: Option<&str>) -> Result<Binary> {
    let output = Process::new(ess)
        .arg("--version")
        .env("ESS_TOOLCHAIN_DELEGATED", "1")
        .output()
        .with_context(|| format!("cannot run {} --version", ess.display()))?;
    let printed = String::from_utf8_lossy(&output.stdout);
    let version = printed
        .trim()
        .strip_prefix("ess ")
        .ok_or_else(|| anyhow!("{} --version printed `{}`", ess.display(), printed.trim()))?
        .to_owned();
    let bytes = fs::read(ess).with_context(|| format!("cannot read {}", ess.display()))?;
    let commit = match commit {
        Some(commit) => Some(commit.to_owned()),
        None if ess.starts_with(root) => git(root, &["rev-parse", "HEAD"]).ok(),
        None => None,
    };
    Ok(Binary {
        version,
        commit,
        sha256: hex(&Sha256::digest(&bytes)),
    })
}

/// Per input name, the cap `records` give it.
fn caps_from(root: &Path, files: &[PathBuf]) -> Result<BTreeMap<String, u64>> {
    let mut caps = BTreeMap::new();
    for file in files {
        let record = read_record(root, &file.display().to_string())?;
        for input in record
            .inputs
            .iter()
            .filter(|input| input.status == Status::Ok)
        {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Seconds.
            let cap = ((input.wall_seconds * CAP_FACTOR).ceil() as u64).max(CAP_MIN_SECONDS);
            caps.insert(input.name.clone(), cap);
        }
    }
    Ok(caps)
}

#[allow(clippy::too_many_lines)] // One measurement, step by step.
fn synth(root: &Path, args: &SynthArgs) -> Result<String> {
    if !cfg!(unix) {
        bail!("perf synth measures through getrusage and runs on Unix only");
    }
    let manifest = read_manifest(root)?;
    let inputs = selected(&manifest, args)?;
    let ess = args
        .ess
        .as_ref()
        .ok_or_else(|| anyhow!("--ess names no binary"))?;
    let ess = std::path::absolute(if ess.is_absolute() {
        ess.clone()
    } else {
        std::env::current_dir()?.join(ess)
    })?;
    let mut sources = BTreeMap::new();
    for pair in &args.source {
        let (name, directory) = pair
            .split_once('=')
            .ok_or_else(|| anyhow!("--source {pair}: not `<name>=<directory>`"))?;
        sources.insert(name.to_owned(), std::path::absolute(directory)?);
    }
    let caps = caps_from(root, &args.cap_from)?;
    let binary = binary(root, &ess, args.commit.as_deref())?;
    let work = root.join("target/perf/work");
    fs::create_dir_all(&work)?;
    let me = std::env::current_exe().context("cannot name this executable")?;
    let started = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let mut host = host(load());
    let mut measured = Vec::new();
    for input in &inputs {
        let base = checkout(root, input, &sources)?;
        let path = base.join(&input.path);
        let source = match (&input.repository, &input.commit) {
            (Some(url), Some(commit)) => format!("{url}@{commit}:{}", input.path),
            _ => tree_digest(&path)?,
        };
        let suite = work.join(format!("{}.json", input.name));
        let log = work.join(format!("{}.log", input.name));
        let _ = fs::remove_file(&suite);
        let cap = caps.get(&input.name).copied().unwrap_or(args.cap);
        let mut command = Process::new(&me);
        command
            .args(["perf", "child", "--cap", &cap.to_string(), "--memory-cap"])
            .arg(args.memory_cap.to_string())
            .arg("--log")
            .arg(&log)
            .arg("--directory")
            .arg(&base)
            .arg("--")
            .arg(&ess)
            .args(["verify", "conform", "synthesize", "--path"])
            .arg(&path);
        if let Some(scenarios) = &input.scenarios {
            command.arg("--scenarios").arg(base.join(scenarios));
        }
        command
            .args(["--compact", "--jobs", &manifest.jobs.to_string()])
            .args(&input.arguments)
            .arg("--out")
            .arg(&suite)
            .stdin(Stdio::null())
            .stderr(Stdio::inherit());
        eprintln!("perf: {} ({} s cap)", input.name, cap);
        let output = command.output().context("cannot run perf child")?;
        if !output.status.success() {
            bail!(
                "perf child for {} failed: {}",
                input.name,
                String::from_utf8_lossy(&output.stdout).trim()
            );
        }
        let usage: Usage = serde_json::from_slice(&output.stdout)
            .with_context(|| format!("perf child for {} printed no usage", input.name))?;
        let text = fs::read_to_string(&log).unwrap_or_default();
        let (authored, refusals) = summary_counts(&text);
        let mut status = usage.status;
        let mut scenarios = None;
        let mut digest = None;
        if status == Status::Ok {
            match fs::read(&suite) {
                Ok(bytes) => {
                    let document: serde_json::Value = serde_json::from_slice(&bytes)
                        .with_context(|| format!("{} is no JSON", suite.display()))?;
                    scenarios = document
                        .get("scenarios")
                        .and_then(serde_json::Value::as_object)
                        .map(|scenarios| scenarios.len() as u64);
                    digest = Some(hex(&Sha256::digest(&bytes)));
                }
                Err(_) => status = Status::Failed,
            }
        }
        #[allow(clippy::cast_precision_loss)] // Counts far below 2^52.
        let per_scenario = scenarios
            .filter(|count| *count > 0)
            .map(|count| round(usage.wall_seconds * 1000.0 / count as f64, 3));
        // The last line `ess` printed, where it wrote no suite, with this host's paths taken out.
        let message = (status != Status::Ok).then(|| {
            text.lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("")
                .replace(&base.display().to_string(), "<checkout>")
                .replace(&root.display().to_string(), ".")
                .chars()
                .take(200)
                .collect()
        });
        #[allow(clippy::cast_precision_loss)] // KiB far below 2^52.
        let peak_mib = round(usage.peak_kib as f64 / 1024.0, 1);
        measured.push(Measured {
            name: input.name.clone(),
            set: input.set.clone(),
            source,
            status,
            cap_seconds: cap,
            wall_seconds: round(usage.wall_seconds, 3),
            user_seconds: round(usage.user_seconds, 3),
            system_seconds: round(usage.system_seconds, 3),
            peak_mib,
            scenarios,
            authored,
            refusals,
            ms_per_scenario: per_scenario,
            suite_sha256: digest,
            message,
        });
    }
    host.load_after = load();
    measured.sort_by(|a, b| a.name.cmp(&b.name));
    let record = Record {
        format: FORMAT.to_owned(),
        ess: binary,
        label: args.label.clone(),
        host,
        unix_time: started,
        jobs: manifest.jobs,
        inputs: measured,
    };
    let line = serde_json::to_string(&record)?;
    let out = args.out.clone().unwrap_or_else(|| {
        root.join("target/perf")
            .join(format!("{}-{started}.json", record.ess.version))
    });
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&out, format!("{line}\n"))?;
    let mut text = table(&record);
    let _ = writeln!(text, "record: {}", out.display());
    if args.record {
        let history = root.join(HISTORY);
        let mut existing = fs::read_to_string(&history).unwrap_or_default();
        if !existing.is_empty() && !existing.ends_with('\n') {
            existing.push('\n');
        }
        existing.push_str(&line);
        existing.push('\n');
        fs::write(&history, existing)?;
        let _ = writeln!(text, "appended to {HISTORY}");
    }
    Ok(text)
}

/// The record as a table, one row per input.
pub fn table(record: &Record) -> String {
    let mut text = format!(
        "ess {}{}{} on {} cpus, {} jobs\n\
         | input | set | status | wall s | ms/scenario | peak MiB | scenarios | refusals |\n\
         |---|---|---|---|---|---|---|---|\n",
        record.ess.version,
        record
            .ess
            .commit
            .as_deref()
            .map(|commit| format!(" ({})", &commit[..commit.len().min(10)]))
            .unwrap_or_default(),
        record
            .label
            .as_deref()
            .map(|label| format!(" [{label}]"))
            .unwrap_or_default(),
        record.host.cpus,
        record.jobs
    );
    let shown = |value: Option<u64>| value.map_or("-".to_owned(), |value| value.to_string());
    for input in &record.inputs {
        let _ = writeln!(
            text,
            "| {} | {} | {:?} | {:.1} | {} | {:.0} | {} | {} |",
            input.name,
            input.set,
            input.status,
            input.wall_seconds,
            input
                .ms_per_scenario
                .map_or("-".to_owned(), |value| format!("{value:.1}")),
            input.peak_mib,
            shown(input.scenarios),
            shown(input.refusals),
        );
    }
    text
}

/// Reads `<file>` (its last record) or `<file>@<selector>` (the last record whose label is the
/// selector, or that has no label and whose version is the selector).
pub fn read_record(root: &Path, selector: &str) -> Result<Record> {
    let (file, wanted) = match selector.rsplit_once('@') {
        Some((file, wanted)) if !wanted.contains('/') => (file, Some(wanted)),
        _ => (selector, None),
    };
    // A path relative to the working directory, else to the workspace root.
    let path = if Path::new(file).is_absolute() || Path::new(file).exists() {
        PathBuf::from(file)
    } else {
        root.join(file)
    };
    let text =
        fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
    pick_record(&text, wanted).with_context(|| format!("in {}", path.display()))
}

/// The last record of a history text that `wanted` selects.
pub fn pick_record(text: &str, wanted: Option<&str>) -> Result<Record> {
    let mut found = None;
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let record: Record = serde_json::from_str(line)
            .with_context(|| format!("line {} is no record", index + 1))?;
        if record.format != FORMAT {
            bail!(
                "line {}: format `{}`, not `{FORMAT}`",
                index + 1,
                record.format
            );
        }
        let matches = wanted.is_none_or(|wanted| match &record.label {
            Some(label) => label == wanted,
            None => record.ess.version == wanted,
        });
        if matches {
            found = Some(record);
        }
    }
    found.ok_or_else(|| anyhow!("no record matches `{}`", wanted.unwrap_or("*")))
}

/// What [`compare`] found.
#[derive(Debug, Default)]
pub struct Outcome {
    /// One line per input.
    pub report: String,
    /// One line per regression; empty when the comparison passes.
    pub failures: Vec<String>,
}

fn ratio(new: f64, old: f64) -> f64 {
    if old > 0.0 {
        new / old
    } else if new > 0.0 {
        f64::INFINITY
    } else {
        1.0
    }
}

/// Holds `new` to `old` input by input, under the thresholds of each input's set, and each gate
/// input to the record of its floor release among `floors`.
///
/// An input fails when it did not write a suite; when its time per scenario grew by more than the
/// set's factor and its wall time by more than the noise; when its wall time grew by more than the
/// set's slack; when its peak memory grew by more than the set's factor and by more than the
/// noise; when its time per scenario is more than the floor factor of the floor's; and, with
/// `same_suites`, when its suite's digest changed. An input whose source differs between the
/// records, or that `old` did not finish, is reported and not held to `old`. An input with a
/// known regression is reported against its floor and not held to it, and one that stopped where
/// `old` stopped too is reported as equal.
#[allow(clippy::too_many_lines)] // One rule per threshold, each beside its message.
pub fn compare(
    manifest: &Manifest,
    old: &Record,
    new: &Record,
    floors: &[Record],
    same_suites: bool,
) -> Outcome {
    let mut outcome = Outcome::default();
    let _ = writeln!(outcome.report, "{} -> {}", describe(old), describe(new));
    if old.host.cpus != new.host.cpus {
        let _ = writeln!(
            outcome.report,
            "note: the records come from different hosts ({} and {} cpus)",
            old.host.cpus, new.host.cpus
        );
    }
    let before: BTreeMap<&str, &Measured> = old
        .inputs
        .iter()
        .map(|input| (input.name.as_str(), input))
        .collect();
    for input in &new.inputs {
        let mut fail = |message: String| {
            outcome.failures.push(format!("{}: {message}", input.name));
        };
        let thresholds = manifest.sets.get(&input.set);
        let known = manifest
            .inputs
            .iter()
            .find(|declared| declared.name == input.name)
            .and_then(|declared| declared.known_regression.as_deref());
        let stopped_before = before
            .get(input.name.as_str())
            .filter(|earlier| earlier.source == input.source && earlier.status == input.status);
        if let (Some(story), Some(earlier), true) =
            (known, stopped_before, input.status != Status::Ok)
        {
            let _ = writeln!(
                outcome.report,
                "{}: {:?}, as in {}: equal, not a pass of its floor (known regression {story}, {:.0} -> {:.0} s)",
                input.name,
                input.status,
                old.ess.version,
                earlier.wall_seconds,
                input.wall_seconds
            );
            continue;
        }
        if input.status != Status::Ok {
            fail(format!(
                "{:?} after {:.0} s (cap {} s), no suite{}",
                input.status,
                input.wall_seconds,
                input.cap_seconds,
                input
                    .message
                    .as_deref()
                    .map(|message| format!(": {message}"))
                    .unwrap_or_default()
            ));
            let _ = writeln!(outcome.report, "{}: {:?}", input.name, input.status);
            continue;
        }
        let Some(thresholds) = thresholds else {
            let _ = writeln!(
                outcome.report,
                "{}: set `{}` has no thresholds, not compared",
                input.name, input.set
            );
            continue;
        };
        if let (Some(floor_ratio), Some(floor)) =
            (thresholds.floor_ratio, floor_of(manifest, floors, input))
        {
            if let (Some(now), Some(then)) = (input.ms_per_scenario, floor.1.ms_per_scenario) {
                let factor = ratio(now, then);
                let _ = writeln!(
                    outcome.report,
                    "{}: {factor:.2}x the time per scenario of its floor {} ({then:.1} -> {now:.1} ms)",
                    input.name, floor.0
                );
                if let (true, Some(story)) = (factor > floor_ratio, known) {
                    let _ = writeln!(
                        outcome.report,
                        "{}: over {floor_ratio}x its floor, reported and not held: known regression {story}",
                        input.name
                    );
                } else if factor > floor_ratio {
                    fail(format!(
                        "{factor:.2}x the time per scenario of {} ({then:.1} -> {now:.1} ms), over {floor_ratio}x",
                        floor.0
                    ));
                }
            }
        }
        let Some(earlier) = before.get(input.name.as_str()) else {
            let _ = writeln!(outcome.report, "{}: new input, not compared", input.name);
            continue;
        };
        if earlier.source != input.source {
            let _ = writeln!(
                outcome.report,
                "{}: its source changed, not compared",
                input.name
            );
            continue;
        }
        if earlier.status != Status::Ok {
            let _ = writeln!(
                outcome.report,
                "{}: finished where the old record's was {:?}",
                input.name, earlier.status
            );
            continue;
        }
        let time = match (earlier.ms_per_scenario, input.ms_per_scenario) {
            (Some(then), Some(now)) => ratio(now, then),
            _ => ratio(input.wall_seconds, earlier.wall_seconds),
        };
        let grew = input.wall_seconds - earlier.wall_seconds;
        let memory = ratio(input.peak_mib, earlier.peak_mib);
        let more = input.peak_mib - earlier.peak_mib;
        let suite = if earlier.suite_sha256 == input.suite_sha256 {
            "same suite"
        } else {
            "suite changed"
        };
        let _ = writeln!(
            outcome.report,
            "{}: time/scenario {time:.2}x ({:.1} -> {:.1} s), memory {memory:.2}x ({:.0} -> {:.0} MiB), {suite}",
            input.name, earlier.wall_seconds, input.wall_seconds, earlier.peak_mib, input.peak_mib
        );
        if time > thresholds.time_ratio && grew > thresholds.noise_seconds {
            fail(format!(
                "time per scenario {time:.2}x, over {}x ({:.1} -> {:.1} s)",
                thresholds.time_ratio, earlier.wall_seconds, input.wall_seconds
            ));
        }
        if let Some(slack) = thresholds.time_slack_seconds {
            if grew > slack {
                fail(format!(
                    "wall time +{grew:.0} s, over +{slack} s ({:.1} -> {:.1} s)",
                    earlier.wall_seconds, input.wall_seconds
                ));
            }
        }
        if memory > thresholds.memory_ratio && more > thresholds.noise_mib {
            fail(format!(
                "peak memory {memory:.2}x, over {}x ({:.0} -> {:.0} MiB)",
                thresholds.memory_ratio, earlier.peak_mib, input.peak_mib
            ));
        }
        if same_suites && earlier.suite_sha256 != input.suite_sha256 {
            fail(format!(
                "the suite changed ({} -> {} scenarios)",
                earlier.scenarios.unwrap_or(0),
                input.scenarios.unwrap_or(0)
            ));
        }
    }
    for name in before.keys() {
        if !new.inputs.iter().any(|input| input.name == *name) {
            let _ = writeln!(outcome.report, "{name}: not measured in the new record");
        }
    }
    outcome
}

fn describe(record: &Record) -> String {
    format!(
        "{}{}",
        record.ess.version,
        record
            .label
            .as_deref()
            .map(|label| format!(" [{label}]"))
            .unwrap_or_default()
    )
}

/// The floor release's measurement of `input`, from the floor records, where it finished on the
/// same source.
fn floor_of<'a>(
    manifest: &Manifest,
    floors: &'a [Record],
    input: &Measured,
) -> Option<(&'a str, &'a Measured)> {
    let wanted = manifest
        .inputs
        .iter()
        .find(|declared| declared.name == input.name)?
        .floor
        .as_deref()?;
    floors
        .iter()
        .filter(|record| record.ess.version == wanted)
        .flat_map(|record| {
            record
                .inputs
                .iter()
                .map(move |measured| (record.ess.version.as_str(), measured))
        })
        .find(|(_, measured)| {
            measured.name == input.name
                && measured.source == input.source
                && measured.status == Status::Ok
        })
}

/// A version tag's numbers, where the tag is `<major>.<minor>.<patch>`.
fn version_of(tag: &str) -> Option<(u64, u64, u64)> {
    let mut parts = tag.split('.').map(str::parse::<u64>);
    let version = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    parts.next().is_none().then_some(version)
}

/// The newest version tag of `merged`.
pub fn baseline(merged: &[String]) -> Option<&str> {
    merged
        .iter()
        .filter_map(|tag| version_of(tag).map(|version| (version, tag.as_str())))
        .max()
        .map(|(_, tag)| tag)
}

fn releases(root: &Path, args: &ReleasesArgs) -> Result<String> {
    let manifest = read_manifest(root)?;
    let floors: BTreeSet<&str> = manifest
        .inputs
        .iter()
        .filter_map(|input| input.floor.as_deref())
        .collect();
    let published = match &args.published {
        Some(path) => Some(
            fs::read_to_string(path)
                .with_context(|| format!("cannot read {}", path.display()))?
                .lines()
                .map(|line| line.trim().to_owned())
                .filter(|line| !line.is_empty())
                .collect::<BTreeSet<String>>(),
        ),
        None => None,
    };
    let base = last_release(root, published.as_ref())?;
    Ok(format!(
        "floors={}\nbaseline={base}\n",
        floors.into_iter().collect::<Vec<_>>().join(" ")
    ))
}

/// The release the commit under test was made on: the newest version tag merged into `HEAD^1`, its
/// first parent. A tag at `HEAD` is the release being measured. A pull request's merge commit
/// carries its head's tags through its second parent, and a hotfix is tagged before its pull
/// request runs, while its release is not published yet. With `published`, only a tag it holds
/// counts: a release whose run failed leaves its tag on `main` and no archive to measure against.
fn last_release(root: &Path, published: Option<&BTreeSet<String>>) -> Result<String> {
    let merged: Vec<String> = git(root, &["tag", "--merged", "HEAD^1"])?
        .lines()
        .filter(|tag| published.is_none_or(|published| published.contains(*tag)))
        .map(str::to_owned)
        .collect();
    baseline(&merged)
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("no version tag is merged into HEAD^1, the first parent of HEAD"))
}

/// The resident memory of `pid` in KiB, on Linux.
fn resident_kib(pid: u32) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|number| number.parse().ok())
}

fn child(args: &ChildArgs) -> Result<String> {
    use nix::sys::resource::{getrusage, UsageWho};
    let log = fs::File::create(&args.log)
        .with_context(|| format!("cannot create {}", args.log.display()))?;
    let (program, rest) = args
        .command
        .split_first()
        .ok_or_else(|| anyhow!("no command"))?;
    let start = Instant::now();
    let mut process = Process::new(program)
        .args(rest)
        .current_dir(&args.directory)
        .env("ESS_TOOLCHAIN_DELEGATED", "1")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()
        .with_context(|| format!("cannot start {program}"))?;
    let cap = Duration::from_secs(args.cap);
    let memory_cap = args.memory_cap.saturating_mul(1024);
    let mut killed = None;
    let exit = loop {
        if let Some(status) = process.try_wait()? {
            break status;
        }
        if killed.is_none() {
            if start.elapsed() > cap {
                killed = Some(Status::Timeout);
            } else if resident_kib(process.id()).is_some_and(|kib| kib > memory_cap) {
                killed = Some(Status::Memory);
            }
            if killed.is_some() {
                let _ = process.kill();
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let wall = start.elapsed().as_secs_f64();
    let usage = getrusage(UsageWho::RUSAGE_CHILDREN)?;
    let seconds = |time: nix::sys::time::TimeVal| {
        #[allow(clippy::cast_precision_loss)] // Seconds far below 2^52.
        let whole = time.tv_sec() as f64;
        #[allow(clippy::cast_precision_loss)]
        let micros = time.tv_usec() as f64;
        whole + micros / 1e6
    };
    #[allow(clippy::cast_sign_loss)] // A peak is never negative.
    let peak = usage.max_rss().max(0) as u64;
    // Bytes on Apple's systems, KiB elsewhere.
    let peak_kib = if cfg!(target_vendor = "apple") {
        peak / 1024
    } else {
        peak
    };
    let status = killed.unwrap_or(if exit.success() {
        Status::Ok
    } else {
        Status::Failed
    });
    let usage = Usage {
        status,
        exit: exit.code(),
        wall_seconds: wall,
        user_seconds: seconds(usage.user_time()),
        system_seconds: seconds(usage.system_time()),
        peak_kib,
    };
    Ok(format!("{}\n", serde_json::to_string(&usage)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> Manifest {
        let text = "format: ess-perf-benchmarks/1
jobs: 4
sets:
  neutral: {time_ratio: 1.5, time_slack_seconds: 60, memory_ratio: 1.3, noise_seconds: 2, noise_mib: 64}
  gate: {time_ratio: 1.25, memory_ratio: 1.25, noise_seconds: 2, noise_mib: 64, floor_ratio: 2}
inputs:
  - {name: small, set: neutral, path: examples/small}
  - {name: large, set: gate, path: blocks, repository: https://example.org/specs, commit: 0123456789012345678901234567890123456789, floor: 0.1.0}
  - {name: slow, set: gate, path: slow, repository: https://example.org/specs, commit: 0123456789012345678901234567890123456789, floor: 0.1.0, known_regression: \"story:a-known-regression\"}
";
        let manifest: Manifest = ess_yaml::from_str(text).unwrap();
        check_manifest(&manifest).unwrap();
        manifest
    }

    fn measured(
        name: &str,
        set: &str,
        wall: f64,
        scenarios: u64,
        mib: f64,
        digest: &str,
    ) -> Measured {
        #[allow(clippy::cast_precision_loss)]
        let per = wall * 1000.0 / scenarios as f64;
        Measured {
            name: name.to_owned(),
            set: set.to_owned(),
            source: format!("{name}-source"),
            status: Status::Ok,
            cap_seconds: 900,
            wall_seconds: wall,
            user_seconds: wall,
            system_seconds: 0.0,
            peak_mib: mib,
            scenarios: Some(scenarios),
            authored: Some(0),
            refusals: Some(0),
            ms_per_scenario: Some(per),
            suite_sha256: Some(digest.to_owned()),
            message: None,
        }
    }

    fn record(version: &str, inputs: Vec<Measured>) -> Record {
        Record {
            format: FORMAT.to_owned(),
            ess: Binary {
                version: version.to_owned(),
                commit: None,
                sha256: "0".repeat(64),
            },
            label: None,
            host: Host {
                cpus: 4,
                os: "linux".to_owned(),
                load_before: None,
                load_after: None,
            },
            unix_time: 0,
            jobs: 4,
            inputs,
        }
    }

    fn base() -> Record {
        record(
            "0.2.0",
            vec![
                measured("small", "neutral", 20.0, 100, 1000.0, "a"),
                measured("large", "gate", 100.0, 1000, 4000.0, "b"),
            ],
        )
    }

    fn failures(new: &Record, floors: &[Record], same: bool) -> Vec<String> {
        compare(&manifest(), &base(), new, floors, same).failures
    }

    #[test]
    fn a_record_within_every_threshold_passes() {
        let new = record(
            "0.3.0",
            vec![
                measured("small", "neutral", 29.0, 100, 1290.0, "a"),
                measured("large", "gate", 124.0, 1000, 4990.0, "b"),
            ],
        );
        assert_eq!(failures(&new, &[], true), Vec::<String>::new());
    }

    #[test]
    fn time_over_the_sets_factor_fails_and_under_the_noise_does_not() {
        let new = record(
            "0.3.0",
            vec![
                measured("small", "neutral", 31.0, 100, 1000.0, "a"),
                measured("large", "gate", 126.0, 1000, 4000.0, "b"),
            ],
        );
        let found = failures(&new, &[], false);
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(
            found[0].starts_with("small: time per scenario 1.55x"),
            "{found:#?}"
        );
        assert!(
            found[1].starts_with("large: time per scenario 1.26x"),
            "{found:#?}"
        );
        // Three times as slow, but by one second: noise.
        let quick = record(
            "0.2.0",
            vec![measured("small", "neutral", 0.5, 100, 40.0, "a")],
        );
        let slow = record(
            "0.3.0",
            vec![measured("small", "neutral", 1.5, 100, 40.0, "a")],
        );
        assert!(compare(&manifest(), &quick, &slow, &[], false)
            .failures
            .is_empty());
    }

    #[test]
    fn time_per_scenario_is_held_not_wall_time_alone() {
        // Twice the scenarios in 1.9 times the time: cheaper per scenario.
        let new = record(
            "0.3.0",
            vec![measured("large", "gate", 190.0, 2000, 4000.0, "c")],
        );
        assert_eq!(failures(&new, &[], false), Vec::<String>::new());
    }

    #[test]
    fn wall_time_over_the_slack_fails_whatever_the_factor() {
        let old = record(
            "0.2.0",
            vec![measured("small", "neutral", 200.0, 100, 1000.0, "a")],
        );
        let new = record(
            "0.3.0",
            vec![measured("small", "neutral", 261.0, 100, 1000.0, "a")],
        );
        let found = compare(&manifest(), &old, &new, &[], false).failures;
        assert_eq!(
            found,
            ["small: wall time +61 s, over +60 s (200.0 -> 261.0 s)"]
        );
    }

    #[test]
    fn memory_over_the_sets_factor_fails() {
        let new = record(
            "0.3.0",
            vec![
                measured("small", "neutral", 20.0, 100, 1310.0, "a"),
                measured("large", "gate", 100.0, 1000, 5010.0, "b"),
            ],
        );
        let found = failures(&new, &[], false);
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(
            found[0].starts_with("small: peak memory 1.31x, over 1.3x"),
            "{found:#?}"
        );
        assert!(
            found[1].starts_with("large: peak memory 1.25x, over 1.25x"),
            "{found:#?}"
        );
    }

    #[test]
    fn a_changed_suite_fails_only_where_the_suites_must_stay() {
        let new = record(
            "0.3.0",
            vec![
                measured("small", "neutral", 20.0, 100, 1000.0, "changed"),
                measured("large", "gate", 100.0, 1000, 4000.0, "b"),
            ],
        );
        assert_eq!(failures(&new, &[], false), Vec::<String>::new());
        assert_eq!(
            failures(&new, &[], true),
            ["small: the suite changed (100 -> 100 scenarios)"]
        );
    }

    #[test]
    fn a_synthesis_that_did_not_finish_fails() {
        let mut stopped = measured("large", "gate", 300.0, 1, 9000.0, "b");
        stopped.status = Status::Timeout;
        stopped.cap_seconds = 300;
        stopped.scenarios = None;
        stopped.ms_per_scenario = None;
        stopped.suite_sha256 = None;
        let new = record("0.3.0", vec![stopped]);
        let found = failures(&new, &[], false);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("large: Timeout after 300 s (cap 300 s)"),
            "{found:#?}"
        );
    }

    #[test]
    fn a_gate_input_over_twice_its_floor_fails() {
        let floor = record(
            "0.1.0",
            vec![measured("large", "gate", 40.0, 1000, 3000.0, "f")],
        );
        let within = record(
            "0.3.0",
            vec![measured("large", "gate", 80.0, 1000, 4000.0, "b")],
        );
        assert_eq!(
            failures(&within, std::slice::from_ref(&floor), false),
            Vec::<String>::new()
        );
        let over = record(
            "0.3.0",
            vec![measured("large", "gate", 82.0, 1000, 4000.0, "b")],
        );
        let found = failures(&over, std::slice::from_ref(&floor), false);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("large: 2.05x the time per scenario of 0.1.0"),
            "{found:#?}"
        );
        // A floor of another release, or of another source, does not count.
        let mut elsewhere = floor;
        elsewhere.inputs[0].source = "other".to_owned();
        assert_eq!(failures(&over, &[elsewhere], false), Vec::<String>::new());
    }

    fn stopped(version: &str, name: &str) -> Record {
        let mut input = measured(name, "gate", 120.0, 1, 3000.0, "x");
        input.status = Status::Timeout;
        input.scenarios = None;
        input.ms_per_scenario = None;
        input.suite_sha256 = None;
        record(version, vec![input])
    }

    #[test]
    fn a_known_regression_is_reported_against_its_floor_and_held_to_the_last_release() {
        let floor = record(
            "0.1.0",
            vec![measured("slow", "gate", 40.0, 1000, 3000.0, "f")],
        );
        let old = record(
            "0.2.0",
            vec![measured("slow", "gate", 100.0, 1000, 4000.0, "b")],
        );
        let held =
            |new: &Record| compare(&manifest(), &old, new, std::slice::from_ref(&floor), false);
        // 2.5x its floor and as fast as the last release: reported, not failed.
        let same = held(&old);
        assert_eq!(same.failures, Vec::<String>::new());
        assert!(
            same.report.contains("slow: over 2x its floor, reported and not held: known regression story:a-known-regression"),
            "{}",
            same.report
        );
        // 26 % over the last release still fails.
        let worse = held(&record(
            "0.3.0",
            vec![measured("slow", "gate", 126.0, 1000, 4000.0, "b")],
        ));
        assert_eq!(worse.failures.len(), 1, "{:#?}", worse.failures);
        assert!(
            worse.failures[0].starts_with("slow: time per scenario 1.26x"),
            "{:#?}",
            worse.failures
        );
        // A synthesis that stops where the last release finished fails.
        assert_eq!(held(&stopped("0.3.0", "slow")).failures.len(), 1);
    }

    #[test]
    fn a_known_regression_that_stops_where_the_last_release_stopped_is_equal_and_only_there() {
        let both = compare(
            &manifest(),
            &stopped("0.2.0", "slow"),
            &stopped("0.3.0", "slow"),
            &[],
            false,
        );
        assert_eq!(both.failures, Vec::<String>::new());
        assert!(
            both.report.contains(
                "slow: Timeout, as in 0.2.0: equal, not a pass of its floor (known regression story:a-known-regression"
            ),
            "{}",
            both.report
        );
        // Without the exception, two stopped syntheses fail.
        let strict = compare(
            &manifest(),
            &stopped("0.2.0", "large"),
            &stopped("0.3.0", "large"),
            &[],
            false,
        );
        assert_eq!(strict.failures.len(), 1, "{:#?}", strict.failures);
    }

    #[test]
    fn a_known_regression_names_an_open_story_of_the_store() {
        let manifest = manifest();
        let slow = manifest
            .inputs
            .iter()
            .find(|input| input.name == "slow")
            .unwrap();
        let story = |status: &str| {
            format!("---\nformat: aep.planning-md/3\nid: story:a-known-regression\nkind: story\nstatus: {status}\n---\n# A\n")
        };
        for status in ["draft", "active", "accepted"] {
            assert!(check_known_regression(slow, Some(&story(status))).is_ok());
        }
        for status in CLOSED {
            let refused = check_known_regression(slow, Some(&story(status)))
                .unwrap_err()
                .to_string();
            assert!(
                refused.contains(&format!("whose story is {status}: remove the exception")),
                "{refused}"
            );
        }
        for missing in [None, Some(story("draft").replace("a-known", "another"))] {
            let refused = check_known_regression(slow, missing.as_deref())
                .unwrap_err()
                .to_string();
            assert!(
                refused.contains("which is no story of the planning store"),
                "{refused}"
            );
        }
        assert!(story_text(Path::new("."), "story:../../etc").is_none());
        assert!(story_text(Path::new("."), "epic:a").is_none());
    }

    #[test]
    fn an_input_whose_source_changed_or_that_the_old_record_missed_is_not_held_to_it() {
        let mut moved = measured("small", "neutral", 90.0, 100, 9000.0, "x");
        moved.source = "moved".to_owned();
        let new = record("0.3.0", vec![moved]);
        let outcome = compare(&manifest(), &base(), &new, &[], true);
        assert!(outcome.failures.is_empty(), "{:#?}", outcome.failures);
        assert!(outcome
            .report
            .contains("small: its source changed, not compared"));
        assert!(outcome
            .report
            .contains("large: not measured in the new record"));
    }

    #[test]
    fn a_selector_picks_the_last_record_of_a_label_or_an_unlabelled_version() {
        let mut head = record("0.2.0", vec![]);
        head.label = Some("head".to_owned());
        head.unix_time = 3;
        let mut first = record("0.2.0", vec![]);
        first.unix_time = 1;
        let mut second = record("0.2.0", vec![]);
        second.unix_time = 2;
        let text = [&first, &second, &head]
            .iter()
            .map(|record| serde_json::to_string(record).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(pick_record(&text, Some("0.2.0")).unwrap().unix_time, 2);
        assert_eq!(pick_record(&text, Some("head")).unwrap().unix_time, 3);
        assert_eq!(pick_record(&text, None).unwrap().unix_time, 3);
        assert!(pick_record(&text, Some("0.9.0")).is_err());
    }

    /// Runs Git in `directory` with no user or system configuration and a fixed identity.
    fn fixture_git(directory: &Path, args: &[&str]) {
        let output = Process::new("git")
            .args(args)
            .current_dir(directory)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "ESS")
            .env("GIT_AUTHOR_EMAIL", "ess@example.org")
            .env("GIT_COMMITTER_NAME", "ESS")
            .env("GIT_COMMITTER_EMAIL", "ess@example.org")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// The last release is the one the commit under test was made on, read from its first
    /// parent. A pull request's merge commit is measured against the newest release of its base,
    /// not against a tag its head carries: a hotfix is tagged before its pull request runs, and
    /// that release is not published yet. A tagged commit is measured against the release before
    /// it, and a later commit against the newest release below it.
    #[test]
    fn the_last_release_is_the_newest_tag_its_first_parent_holds() {
        let scratch = crate::scratch::Scratch::new("ess-xtask-perf-last-release");
        let root = scratch.path();
        let commit = |message: &str| {
            fixture_git(
                root,
                &["commit", "--quiet", "--allow-empty", "--message", message],
            );
        };
        let merge = |branch: &str| {
            fixture_git(
                root,
                &["merge", "--quiet", "--no-ff", "--message", branch, branch],
            );
        };
        fixture_git(root, &["init", "--quiet", "--initial-branch=main"]);
        commit("0.1.0");
        fixture_git(root, &["tag", "0.1.0"]);

        // A hotfix, tagged on its branch before its pull request opens.
        fixture_git(root, &["checkout", "--quiet", "-b", "hotfix/0.1.1"]);
        commit("0.1.1");
        fixture_git(root, &["tag", "0.1.1"]);
        assert_eq!(
            last_release(root, None).unwrap(),
            "0.1.0",
            "the hotfix's tag"
        );

        // Its pull request's merge commit, after `main` moved on.
        fixture_git(root, &["checkout", "--quiet", "main"]);
        commit("main moves on");
        merge("hotfix/0.1.1");
        assert_eq!(
            last_release(root, None).unwrap(),
            "0.1.0",
            "the merge commit of the hotfix's pull request"
        );

        // A release merged, then tagged at its merge commit.
        fixture_git(root, &["checkout", "--quiet", "-b", "integration/0.2.0"]);
        commit("0.2.0");
        fixture_git(root, &["checkout", "--quiet", "main"]);
        merge("integration/0.2.0");
        assert_eq!(
            last_release(root, None).unwrap(),
            "0.1.1",
            "the merge commit of a release's pull request"
        );
        fixture_git(root, &["tag", "0.2.0"]);
        assert_eq!(
            last_release(root, None).unwrap(),
            "0.1.1",
            "the tagged merge commit"
        );
        commit("after 0.2.0");
        assert_eq!(
            last_release(root, None).unwrap(),
            "0.2.0",
            "a later commit of main"
        );
    }

    /// A tag on `main` whose release run failed has no archive: with the published tags named, the
    /// last release is the newest of those, and a tag left out is passed over wherever it sits.
    #[test]
    fn the_last_release_passes_over_a_tag_that_was_never_published() {
        let scratch = crate::scratch::Scratch::new("ess-xtask-perf-last-published");
        let root = scratch.path();
        let commit = |message: &str| {
            fixture_git(
                root,
                &["commit", "--quiet", "--allow-empty", "--message", message],
            );
        };
        fixture_git(root, &["init", "--quiet", "--initial-branch=main"]);
        commit("0.1.0");
        fixture_git(root, &["tag", "0.1.0"]);
        commit("0.1.1");
        fixture_git(root, &["tag", "0.1.1"]);
        commit("a pull request's merge commit");
        let published = |tags: &[&str]| -> BTreeSet<String> {
            tags.iter().map(|tag| (*tag).to_owned()).collect()
        };
        assert_eq!(last_release(root, None).unwrap(), "0.1.1", "no list given");
        assert_eq!(
            last_release(root, Some(&published(&["0.1.0", "0.1.1"]))).unwrap(),
            "0.1.1",
            "every tag published"
        );
        assert_eq!(
            last_release(root, Some(&published(&["0.1.0"]))).unwrap(),
            "0.1.0",
            "0.1.1 is tagged and has no release"
        );
        assert!(
            last_release(root, Some(&published(&[]))).is_err(),
            "no published tag is merged"
        );
    }

    #[test]
    fn the_baseline_is_the_newest_release_tag() {
        let tags = |names: &[&str]| {
            names
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>()
        };
        let merged = tags(&["0.9.0", "0.10.0", "0.10.1", "v2", "0.10.1-rc"]);
        assert_eq!(baseline(&merged), Some("0.10.1"));
        assert_eq!(baseline(&tags(&["v2", "0.10.1-rc"])), None);
        assert_eq!(baseline(&[]), None);
    }

    #[test]
    fn the_summary_line_gives_the_authored_and_refused_counts() {
        let log =
            "warning: x\n925 scenario(s) (30 authored), 200 refusal(s), written to suite.json\n";
        assert_eq!(summary_counts(log), (Some(30), Some(200)));
        assert_eq!(summary_counts("error: refused\n"), (None, None));
    }

    #[test]
    fn the_committed_set_and_history_read() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let manifest = read_manifest(&root).unwrap();
        for input in manifest
            .inputs
            .iter()
            .filter(|input| input.repository.is_none())
        {
            let path = root.join(&input.path);
            assert!(
                path.exists(),
                "{}: {} is missing",
                input.name,
                path.display()
            );
            // A `.yaml` file under `perf/` would be a repository model, which every model walk of the
            // tests (the suite bytes tables among them) synthesizes: `row-set-approvals-6` alone takes
            // 43 s. Benchmark models are `.yaml.in`, which `ess` reads and those walks pass by.
            assert!(
                !input.path.starts_with("perf/")
                    || !Path::new(&input.path).extension().is_some_and(|extension| {
                        extension.eq_ignore_ascii_case("yaml")
                            || extension.eq_ignore_ascii_case("yml")
                    }),
                "{}: {} is a repository model; name it `.yaml.in`",
                input.name,
                input.path
            );
        }
        let text = fs::read_to_string(root.join(HISTORY)).unwrap();
        assert!(pick_record(&text, None).is_ok(), "{HISTORY} holds a record");
    }
}
