//! The synthesized corpus (`tests/support_corpus`): every repository model synthesized once per
//! run by `task synthesized-corpus`, for the tests that walk them all.

mod support_corpus;

use std::path::Path;

use support_corpus::{entry, models, read, root, Entry, CORPUS_WRITE};

/// Writes the corpus under `ESS_SYNTHESIZED_CORPUS_WRITE`. A step of `task synthesized-corpus`,
/// never a test of the suite.
#[test]
#[ignore = "generator: `task synthesized-corpus` runs it before the tests that read the corpus"]
fn write_the_synthesized_corpus() {
    let out = std::env::var_os(CORPUS_WRITE)
        .unwrap_or_else(|| panic!("{CORPUS_WRITE} names the directory to write the corpus to"));
    let written = support_corpus::write(Path::new(&out));
    assert!(written > 100, "the corpus holds every model: {written}");
}

/// The entry of one small model the walk finds.
fn one_entry() -> Entry {
    let label = "crates/verify/ess-conformance/tests/fixtures/affects-where-state.yaml";
    let (_, model) = models(&root())
        .into_iter()
        .find(|(found, _)| found == label)
        .expect("the walk finds the fixture");
    let made = entry(label, model);
    assert_eq!(made.stage, "SYNTHESIZED", "{made:?}");
    made
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("synthesized-corpus-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An entry read back from a corpus is the entry made here: the suite parses to the one synthesis
/// made, and every refusal prints as it did.
#[test]
fn an_entry_read_back_from_a_corpus_is_the_one_made_here() {
    let made = one_entry();
    let dir = scratch("read-back");
    std::fs::write(
        dir.join("corpus.jsonl"),
        format!("{}\n", serde_json::to_string(&made).unwrap()),
    )
    .unwrap();
    std::fs::write(dir.join("key"), support_corpus::key(&root())).unwrap();
    let read = read(&dir, &|_| true);
    assert_eq!(read, vec![made.clone()]);
    let suite = read[0].suite().expect("a suite");
    assert_eq!(
        serde_json::to_string(&suite).unwrap(),
        made.suite.clone().unwrap(),
        "the stored suite reads back byte for byte"
    );
    assert!(!suite.scenarios.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A corpus written from another tree, or cut short before its key, is refused naming the task
/// that writes it, rather than read as this tree's.
#[test]
fn a_corpus_of_another_tree_or_cut_short_is_refused_naming_its_task() {
    let made = one_entry();
    let dir = scratch("refused");
    std::fs::write(
        dir.join("corpus.jsonl"),
        format!("{}\n", serde_json::to_string(&made).unwrap()),
    )
    .unwrap();
    let refusal = |dir: &Path| {
        let dir = dir.to_owned();
        std::panic::catch_unwind(move || read(&dir, &|_| true))
            .expect_err("the corpus is refused")
            .downcast::<String>()
            .map(|message| *message)
            .unwrap_or_default()
    };
    let cut_short = refusal(&dir);
    assert!(
        cut_short.contains("has no key") && cut_short.contains("task synthesized-corpus"),
        "{cut_short}"
    );
    let here = support_corpus::key(&root());
    let other = here.replacen("sources=", "sources=0", 1);
    assert_ne!(other, here);
    std::fs::write(dir.join("key"), other).unwrap();
    let elsewhere = refusal(&dir);
    assert!(
        elsewhere.contains("another tree or build")
            && elsewhere.contains("task synthesized-corpus"),
        "{elsewhere}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
