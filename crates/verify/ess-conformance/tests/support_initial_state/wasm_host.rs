//! A WebAssembly host a test of this package or of `ess-synth` drives, built once, before the
//! tests, by `task conformance-wasm-hosts` (the organization rule `Tests stay fast`;
//! `no_test_builds.rs`). No test builds one: each build compiled `ess-conformance` and its
//! dependencies for `wasm32-unknown-unknown`, which held each of these tests for minutes.
//!
//! A test binary's ignored test `write_the_wasm_host_source` writes the crate under
//! `ESS_CONFORMANCE_WASM_SOURCES/<digest>/`. The task builds every crate written there and puts
//! its module at `ESS_CONFORMANCE_WASM_HOSTS/<digest>.wasm`. A test writes the same sources again in
//! memory, which is cheap, and drives the module built from exactly those bytes.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The workspace crates a host builds against: the four its manifest names and every workspace
/// crate those depend on, the set `support_corpus::SYNTHESIS_CRATES` digests too.
const DEPENDENCY_CRATES: &[&str] = &[
    "ess-compiler",
    "ess-conformance",
    "ess-domain",
    "ess-gen",
    "ess-http",
    "ess-primitives",
    "ess-transport",
    "ess-yaml",
];

/// The SHA-256 of the workspace's `Cargo.lock`, which the task copies into every host, and of the
/// manifest and every file under `src/` of each of [`DEPENDENCY_CRATES`], by path.
fn dependencies() -> &'static [u8] {
    static DIGEST: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    DIGEST.get_or_init(|| {
        fn files_under(directory: &Path, files: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    files_under(&path, files);
                } else {
                    files.push(path);
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut files = vec![root.join("Cargo.lock")];
        let mut found = 0;
        for area in std::fs::read_dir(root.join("crates")).unwrap() {
            let Ok(members) = std::fs::read_dir(area.unwrap().path()) else {
                continue;
            };
            for member in members {
                let member = member.unwrap().path();
                let name = member.file_name().unwrap().to_string_lossy().to_string();
                if DEPENDENCY_CRATES.contains(&name.as_str()) {
                    found += 1;
                    files.push(member.join("Cargo.toml"));
                    files_under(&member.join("src"), &mut files);
                }
            }
        }
        assert_eq!(
            found,
            DEPENDENCY_CRATES.len(),
            "every crate a wasm host builds against is under crates/<area>/"
        );
        files.sort();
        let mut hasher = Sha256::new();
        for file in files {
            let contents = std::fs::read(&file).unwrap();
            hasher.update(
                file.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .as_bytes(),
            );
            hasher.update([0]);
            hasher.update((contents.len() as u64).to_le_bytes());
            hasher.update(&contents);
        }
        hasher.finalize().to_vec()
    })
}

/// The crate of one host: its package name and its files, relative to the crate root.
pub struct WasmHost {
    name: &'static str,
    files: BTreeMap<&'static str, String>,
}

impl WasmHost {
    /// The `cdylib` crate `name` whose `src/lib.rs` is `source`, depending on `ess-conformance` and
    /// the specification crates by path. The path is the same from every crate under
    /// `crates/<area>/`, so a test of `ess-synth` names the same crate as one of this package.
    pub fn new(name: &'static str, source: &str) -> Self {
        let conformance =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../verify/ess-conformance");
        let mut manifest = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[workspace]\n[lib]\ncrate-type = [\"cdylib\"]\n[dependencies]\nserde_json = {{version = \"1\", features = [\"arbitrary_precision\"]}}\n"
        );
        for (dependency, path) in [
            ("ess-conformance", conformance.clone()),
            (
                "ess-primitives",
                conformance.join("../../specify/ess-primitives"),
            ),
            (
                "ess-compiler",
                conformance.join("../../specify/ess-compiler"),
            ),
            ("ess-domain", conformance.join("../../specify/ess-domain")),
        ] {
            writeln!(
                manifest,
                "{dependency} = {{path = {}}}",
                serde_json::to_string(&path.canonicalize().unwrap()).unwrap()
            )
            .unwrap();
        }
        Self {
            name,
            files: BTreeMap::from([
                ("Cargo.toml", manifest),
                (
                    "src/lib.rs",
                    format!("#![allow(dead_code, unused_imports)]\n{source}"),
                ),
            ]),
        }
    }

    /// The same crate with one more line under `[dependencies]`, resolved against the workspace's
    /// `Cargo.lock` like the others.
    #[must_use]
    pub fn with_dependency(mut self, line: &str) -> Self {
        let manifest = self.files.get_mut("Cargo.toml").unwrap();
        manifest.push_str(line);
        manifest.push('\n');
        self
    }

    /// The SHA-256 of every file, path and bytes, as lowercase hex: the name the module goes under.
    /// The sources of the crates it builds against ([`dependencies`]) count too, so a module built
    /// before one of them changed is not found, and its test names the task.
    pub fn digest(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(b"ess-conformance-wasm-host/2\0");
        hasher.update(dependencies());
        for (path, contents) in &self.files {
            hasher.update(path.as_bytes());
            hasher.update([0]);
            hasher.update((contents.len() as u64).to_le_bytes());
            hasher.update(contents.as_bytes());
        }
        hasher
            .finalize()
            .iter()
            .fold(String::new(), |mut out, byte| {
                let _ = write!(out, "{byte:02x}");
                out
            })
    }

    /// Writes the crate under `ESS_CONFORMANCE_WASM_SOURCES/<digest>/`, with the file `module`
    /// naming the module the build leaves, for the task to read.
    pub fn write_source(&self) {
        let root = PathBuf::from(std::env::var_os("ESS_CONFORMANCE_WASM_SOURCES").expect(
            "ESS_CONFORMANCE_WASM_SOURCES names the directory the host sources are written to",
        ));
        std::fs::create_dir_all(&root).unwrap();
        let digest = self.digest();
        let directory = root.join(&digest);
        if directory.exists() {
            return;
        }
        let partial = root.join(format!(".{digest}.{}", std::process::id()));
        for (relative, contents) in &self.files {
            let destination = partial.join(relative);
            std::fs::create_dir_all(destination.parent().unwrap()).unwrap();
            std::fs::write(&destination, contents).unwrap();
        }
        std::fs::write(
            partial.join("module"),
            format!("{}.wasm", self.name.replace('-', "_")),
        )
        .unwrap();
        if std::fs::rename(&partial, &directory).is_err() {
            assert!(directory.is_dir(), "{}: rename into place", self.name);
            std::fs::remove_dir_all(&partial).unwrap();
        }
    }

    /// The module the task built from these sources, as an absolute path, or a panic saying what
    /// to run.
    pub fn built(&self) -> PathBuf {
        let Some(directory) = std::env::var_os("ESS_CONFORMANCE_WASM_HOSTS") else {
            panic!(
                "ESS_CONFORMANCE_WASM_HOSTS is not set: run `task conformance-wasm-hosts` and set \
                 it to the directory that task names, or run the tests through `task test`, which \
                 does both"
            )
        };
        let directory = PathBuf::from(directory);
        let digest = self.digest();
        if let Ok(log) = std::fs::read_to_string(directory.join(format!("{digest}.failed"))) {
            panic!("{}: the host crate does not build:\n{log}", self.name);
        }
        let module = directory.join(format!("{digest}.wasm"));
        assert!(
            module.is_file(),
            "{}: no module {}: run `task conformance-wasm-hosts` again: the host's sources or a crate \
             it builds against changed",
            self.name,
            module.display()
        );
        // Absolute, for a driver that runs in a directory of its own.
        module.canonicalize().unwrap()
    }
}

/// The browser glue `ess-synth` ships, as a module exporting `open`, bound to the host's exports.
pub fn bridge() -> String {
    let page = include_str!("../../../../generate/ess-synth/src/web/page.rs");
    let glue = page
        .split("const GLUE_BODY: &str = r#\"")
        .nth(1)
        .unwrap()
        .split("\"#;")
        .next()
        .unwrap();
    format!("{glue}\nexport const EXPORTS=['ess_input_reserve','ess_dispatch','ess_output_len']; export const REALIZE='ess_realize';\n")
}
