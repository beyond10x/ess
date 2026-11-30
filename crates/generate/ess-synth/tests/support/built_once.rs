//! A program the tests of one binary all run, built once per test run (the organization rule
//! `Tests stay fast`: an expensive product is made once, never per test).
//!
//! Nextest runs every test in its own process, so a program built behind a `OnceLock` is built
//! again by every test that runs it. [`built_once`] names the built file by the digest of every
//! source it is built from, under `CARGO_TARGET_TMPDIR`. The first test that needs it builds it
//! under an exclusive `flock` and moves it into place with a rename; a test beside it waits on the
//! lock and then runs that file, and a later test runs it at once. A lock dies with its process, so
//! a killed test leaves none behind, and a name only a rename writes is never half-built.
#![allow(dead_code)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The file `build` produces from the files under `sources`, built at most once per run.
///
/// `name` names the product; `recipe` says how `build` builds it (the command, its flags and
/// environment) and is part of the digest, so a change to the build names a new file. The caller
/// has written every source `build` reads under `sources`, in a directory of its own process, and
/// nothing else is there yet; `build` builds there and answers the path of the file it built.
pub fn built_once(
    name: &str,
    recipe: &str,
    sources: &[&Path],
    build: impl FnOnce() -> PathBuf,
) -> PathBuf {
    let digest = digest(recipe, sources);
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("built-once");
    let product = root.join(format!("{name}-{digest}"));
    if product.is_file() {
        return product;
    }
    std::fs::create_dir_all(&root).expect("the built-once directory");
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(format!("{name}-{digest}.lock")))
        .expect("the build lock opens");
    rustix::fs::flock(&lock, rustix::fs::FlockOperation::LockExclusive)
        .expect("the build lock is taken");
    if !product.is_file() {
        let made = build();
        let writing = root.join(format!("{name}-{digest}.{}.writing", std::process::id()));
        std::fs::copy(&made, &writing).expect("the built file copies");
        std::fs::rename(&writing, &product).expect("the built file is published");
    }
    product
}

/// The SHA-256 of `recipe` and every file under `sources`, by path relative to its source and in
/// byte order, as 32 lowercase hex digits.
fn digest(recipe: &str, sources: &[&Path]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"ess-synth-built-once/1\0");
    hasher.update(recipe.as_bytes());
    for (index, source) in sources.iter().enumerate() {
        let mut files = Vec::new();
        collect(source, source, &mut files);
        files.sort();
        for relative in files {
            let contents = std::fs::read(source.join(&relative)).expect("a source reads");
            hasher.update([0]);
            hasher.update(index.to_le_bytes());
            hasher.update(relative.as_bytes());
            hasher.update([0]);
            hasher.update((contents.len() as u64).to_le_bytes());
            hasher.update(&contents);
        }
    }
    hasher.finalize()[..16]
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Every file under `directory`, as a `/`-separated path relative to `base`.
fn collect(base: &Path, directory: &Path, files: &mut Vec<String>) {
    for entry in std::fs::read_dir(directory).expect("a source directory reads") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            collect(base, &path, files);
        } else {
            let relative = path.strip_prefix(base).expect("under its source");
            let parts: Vec<_> = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            files.push(parts.join("/"));
        }
    }
}
