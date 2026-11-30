//! The suite format authority for the caller a view is read as
//! (story:a-view-selects-rows-by-a-caller-attribute, source format `ess/39`,
//! `docs/design/caller-values.md`).
//!
//! From `ess/39` a view's `filter:` may compare a field with `caller.<attribute>`
//! (`account_id == caller.account_id`): which rows it holds then depends on **who reads it**, which
//! the suite has to say. A [`ReadAs`](ScenarioStep::ReadAs) step before such a read carries
//! `caller`, the attribute values of the caller the reads after it are sent as, and the runner hands
//! them to the target with each read
//! ([`SemanticViewRequest::caller`](crate::target::SemanticViewRequest::caller)).
//!
//! Such a suite is written in ordinary suite/[`ORDINARY`] or coverage suite/[`COVERAGE`], the pair
//! [`crate::suite_pair_66`] opened. The number moves because of what an older reader does with the
//! field: it would send each read without the caller, and blame the target for the rows of the
//! wrong account or for the refusal of a read no caller sends. A reader that checks this number
//! first refuses the suite instead. The Go and TypeScript runtimes send the caller with each read.

use crate::admission::AdmissionError;
use crate::scenario::{ConformanceSuite, ScenarioStep};

/// The first ordinary suite major that carries the caller of a read.
pub const ORDINARY: u32 = crate::suite_pair_66::ORDINARY;

/// The coverage counterpart of [`ORDINARY`].
pub const COVERAGE: u32 = crate::suite_pair_66::COVERAGE;

/// Why an older suite major refuses the caller of a read.
pub(crate) const REQUIRES: &str =
    "the caller a view is read as (`read_as` with `caller`) requires suite/66 or /67";

/// Whether any read of the suite is sent as a caller.
pub fn used_by(suite: &ConformanceSuite) -> bool {
    suite.scenarios.values().any(|scenario| {
        scenario
            .steps
            .iter()
            .any(|step| matches!(step, ScenarioStep::ReadAs { caller, .. } if !caller.is_empty()))
    })
}

/// The ordinary major a fresh suite needs at least: [`ORDINARY`] when [`used_by`].
pub fn ordinary_floor(suite: &ConformanceSuite) -> Option<u32> {
    used_by(suite).then_some(ORDINARY)
}

/// The coverage major a fresh coverage suite needs at least: [`COVERAGE`] when [`used_by`].
pub fn coverage_floor(suite: &ConformanceSuite) -> Option<u32> {
    used_by(suite).then_some(COVERAGE)
}

/// Refuse an explicitly pinned older format that sends a read as a caller, before serialization
/// or target effects.
pub(crate) fn admit_format(suite: &ConformanceSuite) -> Result<(), AdmissionError> {
    if used_by(suite) && suite.provenance.suite_version.major() < ORDINARY {
        return Err(AdmissionError::new(
            "UnsupportedVocabulary",
            "$suite",
            REQUIRES,
        ));
    }
    Ok(())
}
