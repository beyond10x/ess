//! Adversary cases for story:ess-37-and-conformance-64-65-are-open-for-the-epics-constructs, read
//! against the acceptance's own example: "`ess specify validate` exit 0 on `examples/billing`
//! re-declared at `ess/37`; IR bytes equal apart from the format field". The unit's
//! `epic_formats_open.rs` holds that claim on another fixture, so nothing ran the example named.

use ess_cli::TemporaryDirectory;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn billing() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/billing")
}

fn ess(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ess"))
        .args(args)
        .output()
        .unwrap()
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// `examples/billing`, its header re-declared at `format`.
fn billing_at(directory: &Path, format: &str) -> PathBuf {
    let target = directory.join(format.replace('/', "-"));
    copy(&billing(), &target);
    let system = target.join("system.yaml");
    let text = fs::read_to_string(&system).unwrap();
    let moved = text.replacen("format: ess/1\n", &format!("format: {format}\n"), 1);
    assert_ne!(moved, text, "examples/billing declares format: ess/1");
    fs::write(system, moved).unwrap();
    target
}

fn validate(path: &Path) -> Output {
    ess(&["specify", "validate", "--path", path.to_str().unwrap()])
}

/// What `ess specify validate` says of `path`, apart from the directory and the format it names.
fn judged(path: &Path) -> (Option<i32>, String) {
    let output = validate(path);
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (
        output.status.code(),
        text.replace(path.to_str().unwrap(), "<billing>")
            .replace("ess/36", "ess/N")
            .replace("ess/37", "ess/N")
            .replace("ess/38", "ess/N")
            .replace("ess/39", "ess/N")
            .replace("ess/40", "ess/N"),
    )
}

/// What the acceptance means: billing at `ess/37` is judged exactly as at `ess/36`, refusal for
/// refusal, apart from the directory and the format it names.
#[test]
fn examples_billing_at_ess_37_is_judged_exactly_as_at_ess_36() {
    let directory = TemporaryDirectory::create("adv-t1-billing-36-37").unwrap();
    let older = billing_at(&directory, "ess/36");
    let newer = billing_at(&directory, "ess/37");
    assert_eq!(judged(&older), judged(&newer));
}

/// `ess/38`, opened with no construct, judges billing exactly as `ess/37` does.
#[test]
fn examples_billing_at_ess_38_is_judged_exactly_as_at_ess_37() {
    let directory = TemporaryDirectory::create("adv-t1-billing-37-38").unwrap();
    let older = billing_at(&directory, "ess/37");
    let newer = billing_at(&directory, "ess/38");
    let (older, newer) = (judged(&older), judged(&newer));
    assert_eq!(older, newer, "ess/37: {older:?}\ness/38: {newer:?}");
}

/// `ess/39`, whose one construct is a caller read in a row-reading guard, judges billing exactly
/// as `ess/38` does: billing reads no caller there.
#[test]
fn examples_billing_at_ess_39_is_judged_exactly_as_at_ess_38() {
    let directory = TemporaryDirectory::create("adv-t1-billing-38-39").unwrap();
    let older = billing_at(&directory, "ess/38");
    let newer = billing_at(&directory, "ess/39");
    let (older, newer) = (judged(&older), judged(&newer));
    assert_eq!(older, newer, "ess/38: {older:?}\ness/39: {newer:?}");
}

/// `ess/40`, whose construct is one part of a text (`split_part`) and whose stricter rule refuses a
/// bare word spelling a related identity or an input in a `when_related:` predicate, judges
/// billing exactly as `ess/39` does: billing reads neither.
#[test]
fn examples_billing_at_ess_40_is_judged_exactly_as_at_ess_39() {
    let directory = TemporaryDirectory::create("adv-t1-billing-39-40").unwrap();
    let older = billing_at(&directory, "ess/39");
    let newer = billing_at(&directory, "ess/40");
    let (older, newer) = (judged(&older), judged(&newer));
    assert_eq!(older, newer, "ess/39: {older:?}\ness/40: {newer:?}");
}
