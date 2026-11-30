//! `alphabet:` and `example:` are compared, not left to the residual (`ess-diff/8`).
//!
//! `docs/design/string-alphabet-and-length.md`, section 6: `TypeChange::AlphabetChanged` relates the
//! revisions by set membership alone, as `VariantAdded`/`VariantRemoved` do, and
//! `CommandChange::InputExampleChanged` is `Changed`. Both need `ess-diff/8`.
//!
//! A newtype that comes to wrap another newtype is compared by the values each revision admits,
//! read through every newtype it wraps (`ess-diff/25`): an alphabet reached through the new base
//! is answered as the same alphabet written on the type itself.

use ess_compiler::{ir::EssIr, resolve::compile, source::SourceMap};
use ess_diff::compatibility::{FailOn, Gate};
use ess_diff::{
    classified, diff, Compatibility, DeltaFormat, EssDelta, RawEssDelta, SemanticRelation,
};

use ess_domain::{spec::RawSpecFile, system::Source, Specification};
use Compatibility::{Breaking as B, Compatible as C, Unknown as U};

const KEYPAD: &str = include_str!("../../ess-conformance/tests/fixtures/keypad.yaml");
const ALPHABET: &str = "    alphabet: \"0123456789*#ABCD\"\n";

fn ir(text: &str) -> EssIr {
    let spec = Specification::assemble([(
        Source::new("keypad.yaml"),
        RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}")),
    )])
    .unwrap_or_else(|errors| panic!("{errors}"));
    compile(&spec, &SourceMap::new()).unwrap()
}

fn with_alphabet(alphabet: Option<&str>) -> String {
    let line = alphabet.map_or(String::new(), |alphabet| {
        format!("    alphabet: \"{alphabet}\"\n")
    });
    assert!(KEYPAD.contains(ALPHABET));
    KEYPAD.replacen(ALPHABET, &line, 1)
}

/// The one change between the two revisions, its relation, and the delta read back.
fn only_change(before: &str, after: &str) -> (String, SemanticRelation, EssDelta) {
    let delta = diff(&ir(before), &ir(after)).unwrap();
    let json = delta.to_canonical_json();
    assert_eq!(delta.format.to_string(), "ess-diff/8", "{json}");
    assert!(!json.contains("unclassified"), "{json}");
    assert_eq!(delta.changes().len(), 1, "{json}");
    let change = &delta.changes()[0];
    let raw: RawEssDelta = serde_json::from_str(&json).unwrap();
    assert_eq!(EssDelta::try_from(raw).unwrap(), delta, "it reads back");
    assert_eq!(change.minimum_format(), 8);
    (change.id().to_string(), change.relation(), delta.clone())
}

#[test]
fn an_alphabet_change_is_related_by_set_membership_alone() {
    for (before, after, relation) in [
        (None, Some("0123"), SemanticRelation::Narrowed),
        (Some("0123"), None, SemanticRelation::Expanded),
        (Some("0123"), Some("0123#"), SemanticRelation::Expanded),
        (Some("0123#"), Some("0123"), SemanticRelation::Narrowed),
        (Some("0123"), Some("3210"), SemanticRelation::Changed),
        (Some("0123"), Some("01AB"), SemanticRelation::Changed),
    ] {
        let (id, found, delta) = only_change(&with_alphabet(before), &with_alphabet(after));
        assert_eq!(
            id, "type/keypad.dial.KeySequence/alphabet-changed",
            "{before:?} → {after:?}"
        );
        assert_eq!(found, relation, "{before:?} → {after:?}");
        let json = delta.to_canonical_json();
        assert!(json.contains(r#""kind": "alphabet-changed""#), "{json}");
    }
}

#[test]
fn an_input_example_change_is_reported_and_changes_nothing_a_caller_may_send() {
    let example = |value: &str| {
        KEYPAD.replacen(
            "      - {name: keys, type: keypad.dial.KeySequence}\n    outcomes:",
            &format!(
                "      - {{name: keys, type: keypad.dial.KeySequence, example: \"{value}\"}}\n    outcomes:"
            ),
            1,
        )
    };
    for (before, after) in [
        (KEYPAD.to_owned(), example("12#")),
        (example("12#"), example("999")),
        (example("12#"), KEYPAD.to_owned()),
    ] {
        let (id, relation, delta) = only_change(&before, &after);
        assert_eq!(
            id,
            "command/keypad.dial.SendKeys/input-example-changed/keys"
        );
        assert_eq!(relation, SemanticRelation::Changed);
        let json = delta.to_canonical_json();
        assert!(
            json.contains(r#""kind": "input-example-changed""#),
            "{json}"
        );
    }
}

#[test]
fn a_revision_pair_that_changes_neither_stays_at_its_older_format() {
    let before = ir(KEYPAD);
    let after = ir(&KEYPAD.replace("when: keys.count > 64", "when: keys.count > 32"));
    let delta = diff(&before, &after).unwrap();
    assert_ne!(
        delta.format.to_string(),
        "ess-diff/8",
        "{}",
        delta.to_canonical_json()
    );
}

// ---- an alphabet reached through the newtype a newtype wraps (`ess-diff/25`) -----------------

const KEY_SEQUENCE: &str = "  - name: keypad.dial.KeySequence
    kind: newtype
    of: String
    alphabet: \"0123456789*#ABCD\"
";
const REWRAP: &str = "type/keypad.dial.KeySequence/representation-changed";

/// The keypad with `KeySequence` declared from `declaration`, the lines after its `kind:`, and a
/// newtype `keypad.dial.Keys` declared from `base` the same way when one is given.
fn keys(declaration: &str, base: Option<&str>) -> String {
    let base = base.map_or(String::new(), |base| {
        format!("  - name: keypad.dial.Keys\n    kind: newtype\n{base}")
    });
    assert!(KEYPAD.contains(KEY_SEQUENCE));
    KEYPAD.replacen(
        KEY_SEQUENCE,
        &format!("{base}  - name: keypad.dial.KeySequence\n    kind: newtype\n{declaration}"),
        1,
    )
}

const OF_STRING: &str = "    of: String\n";
const OF_KEYS: &str = "    of: keypad.dial.Keys\n";

/// `of: String` with `alphabet` declared on it.
fn of_string(alphabet: &str) -> String {
    format!("{OF_STRING}    alphabet: \"{alphabet}\"\n")
}

/// The relation and the callers, readers and history answers of the change `id` in the classified
/// delta from `before` to `after`, and the delta.
fn classified_change(
    before: &str,
    after: &str,
    id: &str,
) -> (SemanticRelation, [Compatibility; 3], EssDelta) {
    let delta = classified(&ir(before), &ir(after)).unwrap();
    let json = delta.to_canonical_json();
    let change = delta
        .changes()
        .iter()
        .find(|change| change.id().to_string() == id)
        .unwrap_or_else(|| panic!("no `{id}` in {json}"));
    let compatibility = delta.compatibility_of(&change.id()).unwrap();
    let answers = [
        compatibility.callers(),
        compatibility.readers(),
        compatibility.history(),
    ];
    (change.relation(), answers, delta)
}

#[test]
fn an_alphabet_reached_through_a_new_base_narrows_as_the_same_alphabet_written_in_place() {
    let in_place = classified_change(
        &keys(OF_STRING, None),
        &keys(&of_string("0123"), None),
        "type/keypad.dial.KeySequence/alphabet-changed",
    );
    let rewrapped = classified_change(
        &keys(OF_STRING, None),
        &keys(OF_KEYS, Some(&of_string("0123"))),
        REWRAP,
    );
    let json = rewrapped.2.to_canonical_json();
    assert_eq!(rewrapped.0, SemanticRelation::Narrowed, "{json}");
    assert_eq!(rewrapped.1, [B, C, B], "{json}");
    assert_eq!((rewrapped.0, rewrapped.1), (in_place.0, in_place.1));

    let gate = Gate::new(FailOn::Breaking)
        .judge(&rewrapped.2, None)
        .unwrap();
    assert!(!gate.passed(), "`--fail-on breaking` fails on it: {json}");
}

#[test]
fn an_alphabet_dropped_with_the_base_that_declared_it_widens_as_the_same_alphabet_dropped_in_place()
{
    let in_place = classified_change(
        &keys(&of_string("0123"), None),
        &keys(OF_STRING, None),
        "type/keypad.dial.KeySequence/alphabet-changed",
    );
    let rewrapped = classified_change(
        &keys(OF_KEYS, Some(&of_string("0123"))),
        &keys(OF_STRING, Some(&of_string("0123"))),
        REWRAP,
    );
    let json = rewrapped.2.to_canonical_json();
    assert_eq!(rewrapped.0, SemanticRelation::Expanded, "{json}");
    assert_eq!(rewrapped.1, [C, B, C], "{json}");
    assert_eq!((rewrapped.0, rewrapped.1), (in_place.0, in_place.1));
}

#[test]
fn a_new_base_that_admits_the_same_values_breaks_nobody() {
    for (before, after, base) in [
        // A base that declares nothing.
        (
            OF_STRING.to_owned(),
            OF_KEYS.to_owned(),
            OF_STRING.to_owned(),
        ),
        // The alphabet the type declares, declared again by its new base.
        (
            of_string("0123"),
            format!("{OF_KEYS}    alphabet: \"0123\"\n"),
            of_string("3210"),
        ),
        // A narrower base under the type's own alphabet: every value was already drawn from it.
        (
            of_string("01"),
            format!("{OF_KEYS}    alphabet: \"01\"\n"),
            of_string("0123"),
        ),
    ] {
        let (relation, answers, delta) =
            classified_change(&keys(&before, None), &keys(&after, Some(&base)), REWRAP);
        let json = delta.to_canonical_json();
        assert_eq!(relation, SemanticRelation::Changed, "{json}");
        assert_eq!(answers, [C, C, C], "{json}");
        let change = delta
            .changes()
            .iter()
            .find(|change| change.id().to_string() == REWRAP)
            .unwrap();
        assert!(
            change.describe().ends_with("it admits the same values"),
            "{}",
            change.describe()
        );
    }
}

#[test]
fn a_new_base_whose_values_cannot_be_compared_is_unknown_and_says_why() {
    for (before, base, reason) in [
        // An invariant only: whether it refuses a value is a proof, not a comparison.
        (
            OF_STRING.to_owned(),
            "    of: String\n    invariants:\n      - value.count >= 1\n".to_owned(),
            "it gains invariants",
        ),
        // Another alphabet, neither holding the other.
        (
            of_string("0123"),
            of_string("01AB"),
            "neither alphabet holds the other",
        ),
        // A narrower alphabet, and an invariant less.
        (
            "    of: String\n    invariants:\n      - value.count >= 1\n".to_owned(),
            of_string("0123"),
            "one constraint narrows it and another may widen it",
        ),
    ] {
        let (relation, answers, delta) =
            classified_change(&keys(&before, None), &keys(OF_KEYS, Some(&base)), REWRAP);
        let json = delta.to_canonical_json();
        assert_eq!(relation, SemanticRelation::Changed, "{json}");
        assert_eq!(answers, [U, U, U], "{json}");
        let change = delta
            .changes()
            .iter()
            .find(|change| change.id().to_string() == REWRAP)
            .unwrap();
        assert!(
            change.describe().contains(reason),
            "{reason}: {}",
            change.describe()
        );
    }
}

#[test]
fn a_new_base_with_a_narrower_alphabet_and_invariants_narrows() {
    let base = format!(
        "{}    invariants:\n      - value.count >= 1\n",
        of_string("0123")
    );
    let (relation, answers, delta) =
        classified_change(&keys(OF_STRING, None), &keys(OF_KEYS, Some(&base)), REWRAP);
    let json = delta.to_canonical_json();
    assert_eq!(relation, SemanticRelation::Narrowed, "{json}");
    assert_eq!(answers, [B, C, B], "{json}");
}

#[test]
fn a_rewrap_whose_values_are_compared_is_ess_diff_25_reads_back_and_is_refused_below_it() {
    let (_, _, delta) = classified_change(
        &keys(OF_STRING, None),
        &keys(OF_KEYS, Some(&of_string("0123"))),
        REWRAP,
    );
    let json = delta.to_canonical_json();
    assert_eq!(delta.format.to_string(), "ess-diff/25", "{json}");
    assert!(
        json.contains(r#""admits": {"#) && json.contains(r#""alphabet": "0123""#),
        "{json}"
    );
    let raw: RawEssDelta = serde_json::from_str(&json).unwrap();
    assert_eq!(EssDelta::try_from(raw).unwrap(), delta, "it reads back");
    assert!(delta
        .to_canonical_json_for(DeltaFormat::parse("ess-diff/24").unwrap())
        .is_err());
    let older = json.replacen("\"ess-diff/25\"", "\"ess-diff/24\"", 1);
    let raw: RawEssDelta = serde_json::from_str(&older).unwrap();
    assert!(EssDelta::try_from(raw).is_err(), "{older}");

    // A rewrap between two roots records nothing to compare and keeps its format. The guard over
    // the keys' length is left out on both sides: a `Uuid` has none.
    let unguarded = |text: String| {
        let guard = "      - name: too-long\n        when: keys.count > 64\n        error: keypad.dial.UnsupportedKey\n";
        assert!(text.contains(guard));
        text.replacen(guard, "", 1)
    };
    let delta = classified(
        &ir(&unguarded(keys(OF_STRING, None))),
        &ir(&unguarded(keys("    of: Uuid\n", None))),
    )
    .unwrap();
    let json = delta.to_canonical_json();
    assert!(!json.contains("admits"), "{json}");
    assert_ne!(delta.format.to_string(), "ess-diff/25", "{json}");
}
