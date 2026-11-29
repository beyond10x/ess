//! Adversary pass 1 against beyond10x/ess#266 and #267: suite byte drift.
//!
//! Synthesizes every single-file fixture with bindings or without, the committed examples and the
//! toolchain model, twice each, and requires one document per model. With `ADV_DUMP_DIR` set it
//! also writes each canonical suite and its refusals there, so the same file run at the unit's base
//! commit gives a byte-for-byte comparison. Uses only API the base already has, and reads every
//! model from `ADV_MODEL_ROOT` (default: this checkout) so both runs read the same inputs. Without
//! either variable it reads each model's synthesis from the synthesized corpus
//! (`tests/support_corpus`).

mod support_corpus;

use std::path::{Path, PathBuf};

use ess_compiler::{resolve::compile, source::SourceMap};
use ess_conformance::synthesize::synthesize;
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

fn root() -> PathBuf {
    std::env::var_os("ADV_MODEL_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."),
        PathBuf::from,
    )
}

fn yaml_under(dir: &Path, recurse: bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(path) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if recurse {
                    pending.push(path);
                }
            } else if path.extension().is_some_and(|ext| ext == "yaml") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// One model: its canonical suite and refusals, or why it could not be synthesized.
fn synthesized(files: &[PathBuf], base: &Path) -> String {
    let mut sources = SourceMap::new();
    let mut parsed = Vec::new();
    for path in files {
        let label = path
            .strip_prefix(base)
            .unwrap_or(path)
            .display()
            .to_string();
        let text = std::fs::read_to_string(path).unwrap();
        let raw = match RawSpecFile::parse(&text) {
            Ok(raw) => raw,
            Err(error) => return format!("PARSE {error}"),
        };
        sources.insert(label.clone(), text);
        parsed.push((Source::new(label), raw));
    }
    let spec = match Specification::assemble(parsed) {
        Ok(spec) => spec,
        Err(errors) => return format!("ASSEMBLE {errors}"),
    };
    let ir = match compile(&spec, &sources) {
        Ok(ir) => ir,
        Err(diagnostics) => return format!("COMPILE {diagnostics}"),
    };
    let Ok(synthesis) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| synthesize(&ir)))
    else {
        return "PANIC".to_owned();
    };
    let mut out = synthesis.suite.to_canonical_json().unwrap();
    out.push_str("\n---- refusals\n");
    for refusal in &synthesis.refusals {
        use std::fmt::Write as _;
        writeln!(out, "{refusal}").unwrap();
    }
    out
}

/// The fixture directories whose single files the probe reads, and the systems it reads whole.
const FILE_DIRECTORIES: [&str; 7] = [
    "crates/verify/ess-conformance/tests/fixtures",
    "crates/generate/ess-synth/tests/fixtures",
    "crates/edge/ess-cli/tests/fixtures",
    "crates/specify/ess-compiler/tests/fixtures",
    "crates/specify/ess-domain/tests/fixtures",
    "crates/specify/ess-service-contract/tests/fixtures",
    "crates/generate/ess-entity-runtime/tests/fixtures/contract",
];
const SYSTEMS: [&str; 4] = [
    "examples/billing",
    "examples/gatepass",
    "examples/oracle-fixture",
    "models/toolchain",
];

/// The probe: every model synthesized twice, one document required, each written under
/// `ADV_DUMP_DIR` where it is set. Returns how many synthesized.
fn dump() -> usize {
    let root = root();
    let mut models: Vec<(String, Vec<PathBuf>, PathBuf)> = Vec::new();
    for dir in FILE_DIRECTORIES {
        for file in yaml_under(&root.join(dir), false) {
            let name = format!(
                "{}__{}",
                dir.replace('/', "_"),
                file.file_name().unwrap().to_string_lossy()
            );
            models.push((
                name,
                vec![file.clone()],
                file.parent().unwrap().to_path_buf(),
            ));
        }
    }
    for dir in SYSTEMS {
        let base = root.join(dir);
        models.push((dir.replace('/', "_"), yaml_under(&base, true), base));
    }
    let out = std::env::var_os("ADV_DUMP_DIR").map(PathBuf::from);
    let mut synthesized_count = 0;
    for (name, files, base) in &models {
        let first = synthesized(files, base);
        let second = synthesized(files, base);
        assert_eq!(first, second, "{name}: two syntheses, one document");
        if !first.starts_with("PARSE")
            && !first.starts_with("ASSEMBLE")
            && !first.starts_with("COMPILE")
        {
            synthesized_count += 1;
        }
        if let Some(dir) = &out {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("{name}.out")), &first).unwrap();
        }
    }
    eprintln!("models: {}, synthesized: {synthesized_count}", models.len());
    synthesized_count
}

/// Every model synthesizes to one document. With `ADV_DUMP_DIR` or `ADV_MODEL_ROOT` set, the probe
/// [`dump`] runs: each model synthesized twice here and written for a base comparison. Without, the
/// models are read from the synthesized corpus (`tests/support_corpus`): two syntheses of each here
/// took 283.7 s on CI, over the 60 s test budget. That two syntheses of a model write one document
/// is held for every repository model by `synthesis_suite_bytes_table.rs`, which synthesizes each
/// at one, two and seven jobs and compares the bytes.
#[ignore = "slow lane: reads every model's synthesis from the synthesized corpus; dumps for base comparison where ADV_DUMP_DIR is set"]
#[test]
fn adv_every_model_synthesizes_one_document_and_dumps_for_base_comparison() {
    let synthesized_count = if std::env::var_os("ADV_DUMP_DIR").is_some()
        || std::env::var_os("ADV_MODEL_ROOT").is_some()
    {
        dump()
    } else {
        let entries = support_corpus::entries(&|label| {
            FILE_DIRECTORIES.iter().any(|dir| {
                label
                    .strip_prefix(dir)
                    .and_then(|rest| rest.strip_prefix('/'))
                    .is_some_and(|file| {
                        !file.contains('/')
                            && std::path::Path::new(file)
                                .extension()
                                .is_some_and(|extension| extension == "yaml")
                    })
            }) || label
                .strip_prefix("system-dir:")
                .is_some_and(|system| SYSTEMS.contains(&system))
        });
        let systems = entries
            .iter()
            .filter(|entry| entry.label.starts_with("system-dir:"))
            .count();
        assert_eq!(systems, SYSTEMS.len(), "the corpus holds every system");
        entries
            .iter()
            .filter(|entry| ["SYNTHESIZED", "PANIC"].contains(&entry.stage.as_str()))
            .count()
    };
    assert!(synthesized_count >= 70, "{synthesized_count}");
}
