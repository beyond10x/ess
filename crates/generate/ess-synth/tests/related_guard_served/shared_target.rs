//! A few Cargo target directories for the generated Rust workspaces the tests build, keyed by the
//! third-party packages of the workspace's `Cargo.lock` (the organization rule `Tests stay fast`:
//! an expensive product is made once, never per test).
//!
//! Each test process built the third-party dependencies of a generated workspace into a target
//! directory of its own, so each test paid one cold dependency build. A workspace whose
//! `Cargo.lock` names the same registry packages builds into the same directory under
//! `CARGO_TARGET_TMPDIR` instead, and only its own crates compile.
//!
//! Cargo hashes a workspace's own crates by their path relative to the workspace root, so two
//! generated workspaces that name a crate alike write the same artifact files, and Cargo may take
//! one workspace's crate as fresh for the other. A test therefore holds [`SharedTarget`], a lock
//! across processes, from cleaning its workspace's crates through building to copying out what it
//! runs, and never runs a binary from the shared directory itself.
//!
//! One directory per dependency set made the generated Rust builds of a run queue behind each other.
//! At eight test threads that queue outgrew what the shared dependencies saved: with
//! `served_entry` and `declared_behaviour` building through it too, the ess-synth step took 258 s
//! against 241 s before (2026-11-30, on the build node). So each dependency set has
//! [`DIRECTORIES`] directories, each held by one test at a time, and a test takes the first that is
//! free; each builds the dependencies once.
#![allow(dead_code)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// A lock older than this is taken to belong to a test that was killed: no build of a generated
/// workspace holds it near this long while a test is bounded at 60 s.
const STALE: Duration = Duration::from_secs(120);

/// The target directories of one dependency set: the builds that may run at once. A directory is
/// first used, and builds the dependencies, only while every one before it is held, so a run with
/// fewer builds at once creates fewer.
const DIRECTORIES: usize = 8;

/// A shared target directory of one dependency set, held by this process until dropped.
pub struct SharedTarget {
    directory: PathBuf,
    lock: PathBuf,
}

impl SharedTarget {
    /// Waits for and takes a free directory of the registry packages `lock` (the text of a
    /// generated workspace's `Cargo.lock`) names, which Cargo creates on first use.
    pub fn acquire(lock: &str) -> Self {
        let parent = Path::new(env!("CARGO_TARGET_TMPDIR")).join("generated-rust-targets");
        std::fs::create_dir_all(&parent).expect("the shared target directories' parent");
        let digest = registry_digest(lock);
        loop {
            for index in 0..DIRECTORIES {
                // Beside the directory, not in it: Cargo cleans only a directory it created.
                let held = parent.join(format!("{digest}-{index}.held"));
                let directory = parent.join(format!("{digest}-{index}"));
                match std::fs::create_dir(&held) {
                    Ok(()) => {
                        std::fs::write(held.join("pid"), std::process::id().to_string())
                            .expect("the lock names its holder");
                        // Cargo cleans only a directory it created.
                        if directory.is_dir() && !directory.join("CACHEDIR.TAG").is_file() {
                            let _ = std::fs::remove_dir_all(&directory);
                        }
                        return Self {
                            directory,
                            lock: held,
                        };
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        if abandoned(&held) {
                            let _ = std::fs::remove_dir_all(&held);
                        }
                    }
                    Err(error) => panic!("{}: {error}", held.display()),
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The target directory: pass it as `--target-dir` while this is held.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Whether Cargo has built into the directory: `cargo clean` refuses one it did not create.
    pub fn has_builds(&self) -> bool {
        self.directory.join("CACHEDIR.TAG").is_file()
    }
}

impl Drop for SharedTarget {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.lock);
    }
}

/// Whether the holder of `held` is gone: its process no longer exists (where `/proc` says so),
/// or the lock is older than [`STALE`].
fn abandoned(held: &Path) -> bool {
    if let Ok(pid) = std::fs::read_to_string(held.join("pid")) {
        if Path::new("/proc/self").exists() && !Path::new("/proc").join(pid.trim()).exists() {
            return true;
        }
    }
    held.metadata()
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age > STALE)
}

/// The SHA-256, as lowercase hex, of every `[[package]]` entry of `lock` that has a `source`: the
/// third-party packages, not the workspace's own crates, whose names differ between models.
fn registry_digest(lock: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"ess-synth-generated-rust-target/1\0");
    for entry in lock.split("[[package]]").skip(1) {
        if entry.lines().any(|line| line.starts_with("source = ")) {
            hasher.update(entry.trim().as_bytes());
            hasher.update([0]);
        }
    }
    hasher
        .finalize()
        .iter()
        .fold(String::new(), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}
