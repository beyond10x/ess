//! One emitted Go package, compiled once, replayed against many targets of the same suite.
//!
//! `support_go::assert_parity` writes a fresh package per call, and Go compiles a package again
//! in a directory it has not seen, so a test that holds one suite to several targets paid one
//! compile of the whole runtime per target. The transcript reaches the runtime through the
//! environment (`ESS_TRANSCRIPT`), never through its sources, so one package directory serves
//! every target: the first replay compiles it, every later one reads Go's build cache.
//!
//! A test binary using this declares `mod support_go;` beside `mod support_go_once;`.
#![allow(dead_code)]

use std::collections::BTreeMap;

use ess_conformance::target::ConformanceTarget;
use ess_conformance::{AdmittedSuite, ConformanceSuite};

use crate::support_go;

/// The emitted package for one suite with the transcript target beside it, removed on drop.
pub struct Package {
    directory: support_go::Scratch,
    admitted: AdmittedSuite,
}

impl Package {
    /// Writes the package for `suite`.
    pub fn new(label: &str, suite: &ConformanceSuite) -> Self {
        Self {
            directory: support_go::package(label, suite, &[support_go::TRANSCRIPT_TARGET]),
            admitted: AdmittedSuite::from_suite(suite).unwrap_or_else(|error| panic!("{error}")),
        }
    }

    /// What `support_go::assert_parity` asserts of `suite` and `target`, in this package: the Go
    /// runtime gives the reference verdict for every scenario against `target`'s recorded
    /// answers, and sends every request the reference runner sent. Returns the verdicts.
    pub fn assert_parity<T: ConformanceTarget>(
        &self,
        label: &str,
        target: T,
    ) -> BTreeMap<String, String> {
        let recorder = support_go::Recorder::new(target);
        let rust = support_go::rust_outcomes_admitted(&self.admitted, &recorder);
        let replayed = support_go::replay(&self.directory, &recorder, &[]);
        support_go::assert_compared(label, (rust, replayed))
    }
}
