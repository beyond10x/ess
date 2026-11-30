//! What a newtype admits, read through every newtype it wraps (`ess-diff/25`).
//!
//! A newtype that comes to wrap another newtype keeps its own declaration and takes on its new
//! base's: `KeySequence`, a newtype of `String`, that comes to wrap `Keys`, a newtype of `String`
//! with `alphabet: "0123"`, refuses every value with another character, exactly as it would had it
//! declared the alphabet itself. So a [`TypeChange::RepresentationChanged`] between two newtype
//! chains that end at the same type records what each revision admits, and is related by those
//! values: fewer is `narrowed`, more is `expanded`, and the same values are `changed` with nothing
//! to answer for anywhere the type is used. Where the comparison does not decide, the relation is
//! `changed` and [`ValueOrder::Undecided`] carries the reason a report prints.
//!
//! Each constraint is compared the way the same constraint written on the type is: an alphabet by
//! set membership, a prefix by extension, and invariants only as written, because whether one
//! predicate implies another is a proof rather than a comparison. A set of invariants that only
//! grows can only refuse more values, and decides a narrowing beside a constraint that narrows;
//! on its own it decides nothing, as `invariants-changed` does not.
//!
//! [`TypeChange::RepresentationChanged`]: crate::change::TypeChange::RepresentationChanged

use std::collections::BTreeSet;

use crate::change::SemanticRelation;

/// The first delta format whose `representation-changed` may carry what each revision admits.
pub const ADMITS_DELTA_FORMAT: u32 = 25;

/// What one revision of a newtype admits: its own constraints and those of every newtype it wraps,
/// down to the first type that is not a newtype.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdmittedValues {
    /// The characters every value is drawn from: those every alphabet along the chain holds, in
    /// code point order. Absent when none declares one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alphabet: Option<String>,
    /// Every `prefix:` declared along the chain; a value starts with each.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub prefixes: BTreeSet<String>,
    /// Every invariant declared along the chain, written canonically; a value satisfies each.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub invariants: BTreeSet<String>,
}

/// What a rewrapped newtype admits in the two revisions.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Admits {
    /// In the earlier revision.
    pub before: AdmittedValues,
    /// In the later revision.
    pub after: AdmittedValues,
}

/// How the values the later revision admits relate to those the earlier one admitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueOrder {
    /// The same values.
    Same,
    /// Fewer: every value it admits was admitted, and some value admitted is not.
    Fewer,
    /// More: every value admitted still is, and some value it admits was not.
    More,
    /// Not decided by comparison, for the reason given.
    Undecided(&'static str),
}

/// One constraint's move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Same,
    Fewer,
    More,
    /// Fewer or the same: a value may be refused that was admitted, and none is admitted anew.
    AtMostSame,
    /// More or the same.
    AtLeastSame,
    Undecided(&'static str),
}

impl Admits {
    /// How the values relate.
    pub fn order(&self) -> ValueOrder {
        let steps = [
            alphabet_step(
                self.before.alphabet.as_deref(),
                self.after.alphabet.as_deref(),
            ),
            prefix_step(&self.before.prefixes, &self.after.prefixes),
            invariants_step(&self.before.invariants, &self.after.invariants),
        ];
        if let Some(reason) = steps.iter().find_map(|step| match step {
            Step::Undecided(reason) => Some(*reason),
            _ => None,
        }) {
            return ValueOrder::Undecided(reason);
        }
        let any = |wanted: &[Step]| steps.iter().any(|step| wanted.contains(step));
        let (fewer, more) = (any(&[Step::Fewer]), any(&[Step::More]));
        let (at_most, at_least) = (any(&[Step::AtMostSame]), any(&[Step::AtLeastSame]));
        if fewer && (more || at_least) {
            ValueOrder::Undecided("one constraint narrows it and another may widen it")
        } else if more && at_most {
            ValueOrder::Undecided("one constraint widens it and another may narrow it")
        } else if fewer {
            ValueOrder::Fewer
        } else if more {
            ValueOrder::More
        } else if at_most {
            ValueOrder::Undecided(
                "it gains invariants, and whether they refuse a value is not decided",
            )
        } else if at_least {
            ValueOrder::Undecided(
                "it loses invariants, and whether they refused a value is not decided",
            )
        } else {
            ValueOrder::Same
        }
    }

    /// The relation the values give.
    pub fn relation(&self) -> SemanticRelation {
        match self.order() {
            ValueOrder::Fewer => SemanticRelation::Narrowed,
            ValueOrder::More => SemanticRelation::Expanded,
            ValueOrder::Same | ValueOrder::Undecided(_) => SemanticRelation::Changed,
        }
    }

    /// The clause a report adds to the change: what the values do, or why that is not decided.
    pub fn describe(&self) -> String {
        match self.order() {
            ValueOrder::Same => "it admits the same values".to_owned(),
            ValueOrder::Fewer => "it admits fewer values".to_owned(),
            ValueOrder::More => "it admits more values".to_owned(),
            ValueOrder::Undecided(reason) => {
                format!("whether it admits more or fewer values is not decided: {reason}")
            }
        }
    }
}

/// Two alphabets, by set membership. No alphabet admits every character, so declaring one narrows.
fn alphabet_step(before: Option<&str>, after: Option<&str>) -> Step {
    let set = |alphabet: &str| alphabet.chars().collect::<BTreeSet<char>>();
    match (before, after) {
        (None, None) => Step::Same,
        (None, Some(_)) => Step::Fewer,
        (Some(_), None) => Step::More,
        (Some(was), Some(is)) => {
            let (was, is) = (set(was), set(is));
            if was == is {
                Step::Same
            } else if is.is_subset(&was) {
                Step::Fewer
            } else if is.is_superset(&was) {
                Step::More
            } else {
                Step::Undecided("neither alphabet holds the other")
            }
        }
    }
}

/// Every prefix a chain declares, as the one a value must start with: the longest, when every other
/// one starts it.
fn effective_prefix(prefixes: &BTreeSet<String>) -> Result<Option<&str>, ()> {
    let Some(longest) = prefixes.iter().max_by_key(|prefix| prefix.len()) else {
        return Ok(None);
    };
    if prefixes
        .iter()
        .all(|prefix| longest.starts_with(prefix.as_str()))
    {
        Ok(Some(longest))
    } else {
        Err(())
    }
}

/// Two chains' prefixes, by extension: declaring one, or extending it, narrows.
fn prefix_step(before: &BTreeSet<String>, after: &BTreeSet<String>) -> Step {
    let (Ok(was), Ok(is)) = (effective_prefix(before), effective_prefix(after)) else {
        return Step::Undecided("the prefixes along its newtypes do not extend one another");
    };
    match (was, is) {
        (None, None) => Step::Same,
        (None, Some(_)) => Step::Fewer,
        (Some(_), None) => Step::More,
        (Some(was), Some(is)) if was == is => Step::Same,
        (Some(was), Some(is)) if is.starts_with(was) => Step::Fewer,
        (Some(was), Some(is)) if was.starts_with(is) => Step::More,
        _ => Step::Undecided("neither prefix extends the other"),
    }
}

/// Two chains' invariants, as written: more of them refuse a value no fewer did.
fn invariants_step(before: &BTreeSet<String>, after: &BTreeSet<String>) -> Step {
    if before == after {
        Step::Same
    } else if after.is_superset(before) {
        Step::AtMostSame
    } else if after.is_subset(before) {
        Step::AtLeastSame
    } else {
        Step::Undecided("its invariants differ, and whether one implies another is not decided")
    }
}

#[cfg(test)]
mod tests {
    use super::{Admits, AdmittedValues, ValueOrder};

    fn values(alphabet: Option<&str>, prefixes: &[&str], invariants: &[&str]) -> AdmittedValues {
        AdmittedValues {
            alphabet: alphabet.map(str::to_owned),
            prefixes: prefixes.iter().map(|prefix| (*prefix).to_owned()).collect(),
            invariants: invariants.iter().map(|one| (*one).to_owned()).collect(),
        }
    }

    fn order(before: AdmittedValues, after: AdmittedValues) -> ValueOrder {
        Admits { before, after }.order()
    }

    #[test]
    fn each_constraint_is_compared_as_the_same_constraint_written_in_place() {
        let none = || values(None, &[], &[]);
        for (before, after, expected) in [
            (none(), none(), ValueOrder::Same),
            (none(), values(Some("01"), &[], &[]), ValueOrder::Fewer),
            (values(Some("01"), &[], &[]), none(), ValueOrder::More),
            (none(), values(None, &["x/"], &[]), ValueOrder::Fewer),
            (
                values(None, &["x/"], &[]),
                values(None, &["x/y"], &[]),
                ValueOrder::Fewer,
            ),
            (
                values(None, &["x/y", "x/"], &[]),
                values(None, &["x/"], &[]),
                ValueOrder::More,
            ),
            (
                values(None, &[], &["value.count >= 1"]),
                values(Some("01"), &[], &["value.count >= 1"]),
                ValueOrder::Fewer,
            ),
            (
                none(),
                values(Some("01"), &[], &["value.count >= 1"]),
                ValueOrder::Fewer,
            ),
            (
                values(Some("01"), &[], &["value.count >= 1"]),
                none(),
                ValueOrder::More,
            ),
        ] {
            assert_eq!(
                order(before.clone(), after.clone()),
                expected,
                "{before:?} → {after:?}"
            );
        }
    }

    #[test]
    fn what_a_comparison_does_not_decide_is_undecided_with_its_reason() {
        let none = || values(None, &[], &[]);
        for (before, after, reason) in [
            (
                values(Some("01"), &[], &[]),
                values(Some("0A"), &[], &[]),
                "neither alphabet holds the other",
            ),
            (
                values(None, &["a"], &[]),
                values(None, &["b"], &[]),
                "neither prefix extends the other",
            ),
            (
                none(),
                values(None, &["a", "b"], &[]),
                "do not extend one another",
            ),
            (
                none(),
                values(None, &[], &["value.count >= 1"]),
                "it gains invariants",
            ),
            (
                values(None, &[], &["value.count >= 1"]),
                none(),
                "it loses invariants",
            ),
            (
                values(None, &[], &["value.count >= 1"]),
                values(None, &[], &["value.count >= 2"]),
                "whether one implies another",
            ),
            (
                values(None, &[], &["value.count >= 1"]),
                values(Some("01"), &[], &[]),
                "narrows it and another may widen it",
            ),
            (
                values(Some("01"), &[], &[]),
                values(None, &[], &["value.count >= 1"]),
                "widens it and another may narrow it",
            ),
            (
                values(Some("01"), &[], &[]),
                values(None, &["x"], &[]),
                "narrows it and another may widen it",
            ),
        ] {
            let ValueOrder::Undecided(found) = order(before.clone(), after.clone()) else {
                panic!("{before:?} → {after:?} is decided");
            };
            assert!(found.contains(reason), "{reason}: {found}");
        }
    }
}
