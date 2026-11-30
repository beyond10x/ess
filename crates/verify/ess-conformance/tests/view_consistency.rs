//! View reads in a recorded history are judged at the consistency their view declares
//! (`story:session-and-eventual-view-checks`).
//!
//! The acceptance, case by case:
//!
//! * `billing.invoice.InvoiceById` is `eventual`: recorded against the reference at
//!   `Billing::DEFAULT_LAG`, every read judged for convergence shows what the writes produced, and
//!   the history passes; recorded against a projection that never catches up, it fails, naming the
//!   client and the read that did not converge;
//! * `billing.invoice.OutstandingInvoices` is `read_your_writes`: a read that leaves out the
//!   client's own last write is a violation naming that client and that read;
//! * a read the checker cannot judge, or judges for less than its level promises, is listed with
//!   the reason, and never turns a history into a pass or a violation.
//!
//! The fault-matrix row (`Fault::StaleReadUnderReadYourWrites`) is in `tests/faults.rs`.

mod support_scratch;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ess_compiler::ir::EssIr;
use ess_compiler::resolve::compile;
use ess_compiler::source::SourceMap;
use ess_conformance::faulty;
use ess_conformance::history::Completion;
use ess_conformance::history::{self, History, HistoryRefusal, Operation, Verdict};
use ess_conformance::linearize::{self, Anomaly, DEFAULT_BUDGET, DEFAULT_SETTLE};
use ess_conformance::record::{Atomic, Call, Interleaved, Subject};
use ess_conformance::reference::Billing;
use ess_conformance::scenario::SuiteProvenance;
use ess_conformance::sessions::{self, Act};
use ess_conformance::target::{
    ConformanceTarget, EventObservationRequest, ExternalOutcomeControl, ImplementationIdentity,
    ObservedEvent, RedeliveryRequest, ScenarioContext, SemanticCommandRequest,
    SemanticCommandResult, SemanticViewRequest, SemanticViewResult, TargetError,
};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;
use ess_primitives::facts::Number;
use ess_primitives::node::Node;
use serde_json::{json, Value};

const INVOICE_BY_ID: &str = "billing.invoice.InvoiceById";
const OUTSTANDING: &str = "billing.invoice.OutstandingInvoices";

/// A lag no history here reads past: a projection that, for every purpose of one run, never
/// converges.
const NEVER: u64 = 1 << 40;

/// `examples/billing`, compiled from the files it lives in.
fn billing_model() -> EssIr {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../examples/billing")
        .canonicalize()
        .expect("the billing example exists");
    let mut found: Vec<PathBuf> = Vec::new();
    let mut pending = vec![base.clone()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).expect("the example is readable") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|it| it == "yaml") {
                found.push(path);
            }
        }
    }
    found.sort();
    let mut sources = SourceMap::new();
    let mut parsed = Vec::new();
    for path in found {
        let label = path
            .strip_prefix(&base)
            .expect("inside the example")
            .display()
            .to_string();
        let text = std::fs::read_to_string(&path).expect("readable");
        let raw = RawSpecFile::parse(&text)
            .unwrap_or_else(|error| panic!("{label} is well formed: {error}"));
        sources.insert(label.clone(), text);
        parsed.push((Source::new(label), raw));
    }
    let specification = Specification::assemble(parsed)
        .unwrap_or_else(|errors| panic!("billing validates:\n{errors}"));
    compile(&specification, &sources)
        .unwrap_or_else(|diagnostics| panic!("billing resolves:\n{diagnostics}"))
}

/// A recorded history, written out and read back, as a runner would hand it to the checker.
fn through_the_reader(ir: &EssIr, recorded: &History) -> History {
    let bytes = serde_json::to_vec(recorded).expect("a history serializes");
    history::read(&bytes, &SuiteProvenance::of(ir).spec_digest)
        .unwrap_or_else(|refusal| panic!("the recorded history is admitted: {refusal}"))
}

fn money(amount: f64) -> Node {
    Node::Map(BTreeMap::from([
        (
            "amount".to_owned(),
            Node::Number(Number::new(amount).expect("finite")),
        ),
        (
            "currency".to_owned(),
            Node::Text("amount.currency".to_owned()),
        ),
    ]))
}

fn create() -> Call {
    Call::new(
        "billing.invoice.CreateInvoice",
        BTreeMap::from([
            ("amount".to_owned(), money(5.0)),
            (
                "account_id".to_owned(),
                Node::Text("00000000-0000-4000-8000-0000000000aa".to_owned()),
            ),
            (
                "customer_email".to_owned(),
                Node::Text("payer@example.com".to_owned()),
            ),
        ]),
        Subject::Creates,
    )
}

fn issue(prefix: usize) -> Call {
    Call::new(
        "billing.invoice.IssueInvoice",
        BTreeMap::from([(
            "issued_at".to_owned(),
            Node::Text(format!("2026-01-05T09:00:{:02}Z", prefix + 1)),
        )]),
        Subject::Created(prefix),
    )
}

/// `reads` reads of `InvoiceById`, one client's session.
fn invoice_reads(reads: usize) -> Vec<Act> {
    (0..reads)
        .map(|_| Act::Read(INVOICE_BY_ID.to_owned()))
        .collect()
}

/// Every write in the prefix, then two clients that only read `InvoiceById`, twelve times each:
/// each session reads well past [`DEFAULT_SETTLE`] times after the writes stop, so its later reads
/// are judged for convergence, and the first ones are behind at `Billing::DEFAULT_LAG`.
fn eventual_workload() -> sessions::Workload {
    sessions::Workload {
        prefix: vec![create(), issue(0), create()],
        clients: vec![invoice_reads(12), invoice_reads(12)],
    }
}

/// The instant the writes stop: the latest return of any command.
fn writes_stop(history: &History) -> u64 {
    history
        .operations
        .iter()
        .filter(|operation| {
            operation.command.as_str() != INVOICE_BY_ID && operation.command.as_str() != OUTSTANDING
        })
        .filter_map(|operation| operation.returned_at)
        .max()
        .unwrap_or(0)
}

fn reads_of<'h>(history: &'h History, view: &str) -> Vec<&'h Operation> {
    history
        .operations
        .iter()
        .filter(|operation| operation.command.as_str() == view)
        .collect()
}

/// `true` when `read` is judged for convergence under [`DEFAULT_SETTLE`]: it was invoked after the
/// writes stopped, and its session (its client's reads of `InvoiceById`) had already read
/// `DEFAULT_SETTLE` times after the writes stopped. Instants are compared only by order.
fn settled(history: &History, read: &Operation) -> bool {
    let stopped = writes_stop(history);
    let before = reads_of(history, INVOICE_BY_ID)
        .into_iter()
        .filter(|earlier| {
            earlier.client == read.client
                && earlier.invoked_at > stopped
                && earlier.invoked_at < read.invoked_at
        })
        .count() as u64;
    read.invoked_at > stopped && before >= DEFAULT_SETTLE
}

// ---- eventual -------------------------------------------------------------------------------

#[test]
fn the_billing_references_eventual_invoice_by_id_at_its_default_lag_passes() {
    let model = billing_model();
    for seed in 0..8 {
        let reference = Billing::new();
        let recorded = sessions::record(
            &model,
            &Atomic(&reference),
            &reference,
            &eventual_workload(),
            seed,
        )
        .expect("the workload names what billing declares");
        let history = through_the_reader(&model, &recorded);
        let reads = reads_of(&history, INVOICE_BY_ID);
        assert_eq!(
            reads.len(),
            24,
            "seed {seed}: two clients, twelve reads each"
        );
        assert!(
            reads.iter().all(|read| read.rows.is_some()),
            "seed {seed}: every read records the rows it answered"
        );
        assert!(
            reads
                .iter()
                .any(|read| read.rows.as_ref().is_some_and(Vec::is_empty)),
            "seed {seed}: the first read after the writes is behind, or the lag is not exercised"
        );
        assert!(
            reads.iter().any(|read| settled(&history, read)),
            "seed {seed}: some read is judged for convergence"
        );
        let checked = linearize::check(&model, &history, DEFAULT_BUDGET).expect("checked");
        assert_eq!(
            checked.verdict,
            Verdict::Linearizable,
            "seed {seed}: {checked:?}"
        );
        assert!(
            checked
                .not_judged
                .iter()
                .all(|read| read.reason.starts_with(linearize::BEFORE_SETTLE)),
            "seed {seed}: only the reads before each session settled are listed: {:?}",
            checked.not_judged
        );
        assert_eq!(
            checked.not_judged.len() as u64,
            2 * DEFAULT_SETTLE,
            "seed {seed}: each session's first reads after the writes are listed"
        );
        assert_eq!(checked.read, None);
    }
}

#[test]
fn a_projection_that_never_converges_fails_naming_the_client_and_the_read() {
    let model = billing_model();
    for seed in 0..8 {
        let stuck = Billing::with_lag(NEVER);
        let recorded =
            sessions::record(&model, &Atomic(&stuck), &stuck, &eventual_workload(), seed)
                .expect("recorded");
        let history = through_the_reader(&model, &recorded);
        let checked = linearize::check(&model, &history, DEFAULT_BUDGET).expect("checked");
        assert_eq!(checked.verdict, Verdict::Violation, "seed {seed}");
        let read = checked.read.expect("the violation names a read");
        assert_eq!(read.anomaly, Anomaly::NotConverged, "seed {seed}");
        assert_eq!(read.view, INVOICE_BY_ID);
        assert_eq!(read.consistency, "eventual");
        let named = history
            .operations
            .iter()
            .find(|operation| operation.operation_id.as_str() == read.operation_id)
            .expect("the named read is in the history");
        assert_eq!(named.command.as_str(), INVOICE_BY_ID);
        assert_eq!(named.client, read.client, "the client is the read's own");
        assert!(
            settled(&history, named),
            "convergence is judged only on a read after its session's first `DEFAULT_SETTLE` \
             reads after the writes stop"
        );
        assert!(
            reads_of(&history, INVOICE_BY_ID)
                .into_iter()
                .filter(|earlier| earlier.invoked_at < named.invoked_at)
                .all(|earlier| !settled(&history, earlier)),
            "the named read is the first one judged for convergence"
        );

        let report = linearize::report(&model, &history, DEFAULT_BUDGET).expect("reported");
        let text = report.to_text();
        assert!(
            text.contains(&read.operation_id) && text.contains(&format!("client {}", read.client)),
            "the text report names the client and the read:\n{text}"
        );
        let json: serde_json::Value =
            serde_json::from_str(&report.to_json()).expect("the report is JSON");
        assert_eq!(json["read"]["operation_id"], read.operation_id.as_str());
        assert_eq!(json["read"]["client"], read.client);
        assert_eq!(json["read"]["anomaly"], "not-converged");
        let shrunk = report.shrunk.expect("a violation is shrunk");
        let again = linearize::check(&model, &through_the_reader(&model, &shrunk), DEFAULT_BUDGET)
            .expect("checked");
        assert_eq!(
            again.verdict,
            Verdict::Violation,
            "seed {seed}: {shrunk:#?}"
        );
        assert_eq!(
            again.read.map(|it| (it.operation_id, it.anomaly)),
            Some((read.operation_id.clone(), Anomaly::NotConverged)),
            "the shrunk history is the same violation"
        );
        assert!(
            shrunk.operations.len() < history.operations.len(),
            "the shrink removed something: {shrunk:#?}"
        );
    }
}

#[test]
fn a_larger_settle_judges_fewer_reads_for_convergence() {
    // The same never-converging recording, with `settle` as large as a session: no read is judged
    // for convergence, every one of them may be behind, and every one is listed as not judged.
    let model = billing_model();
    let stuck = Billing::with_lag(NEVER);
    let history = through_the_reader(
        &model,
        &sessions::record(&model, &Atomic(&stuck), &stuck, &eventual_workload(), 0)
            .expect("recorded"),
    );
    let checked = linearize::check_settled(&model, &history, DEFAULT_BUDGET, 12).expect("checked");
    assert_eq!(checked.verdict, Verdict::Linearizable, "{checked:?}");
    assert_eq!(checked.not_judged.len(), 24, "{:?}", checked.not_judged);
    assert!(checked
        .not_judged
        .iter()
        .all(|read| read.reason.starts_with(linearize::BEFORE_SETTLE)));
    let checked = linearize::check_settled(&model, &history, DEFAULT_BUDGET, 1).expect("checked");
    assert_eq!(
        checked.read.map(|it| it.anomaly),
        Some(Anomaly::NotConverged)
    );
}

#[test]
fn an_eventual_read_before_the_writes_settle_may_be_behind() {
    // One client writes while the other reads: a read before the writes stop, or among its
    // session's first `DEFAULT_SETTLE` after, may show any earlier state, including none.
    let model = billing_model();
    let workload = sessions::Workload {
        prefix: vec![create()],
        clients: vec![
            vec![Act::Call(issue(0)), Act::Call(create())],
            invoice_reads(10),
        ],
    };
    let mut sides = (0, 0);
    for seed in 0..32 {
        let stuck = Billing::with_lag(NEVER);
        let history = through_the_reader(
            &model,
            &sessions::record(&model, &Atomic(&stuck), &stuck, &workload, seed).expect("recorded"),
        );
        let judged = reads_of(&history, INVOICE_BY_ID)
            .into_iter()
            .any(|read| settled(&history, read));
        let expected = if judged {
            sides.0 += 1;
            Verdict::Violation
        } else {
            sides.1 += 1;
            Verdict::Linearizable
        };
        let checked = linearize::check(&model, &history, DEFAULT_BUDGET).expect("checked");
        assert_eq!(
            checked.verdict, expected,
            "seed {seed}: a read judged for convergence {judged}"
        );
        if !judged {
            assert!(
                !checked.not_judged.is_empty(),
                "seed {seed}: a history in which no read was judged for convergence says so"
            );
        }
    }
    assert!(
        sides.0 > 0 && sides.1 > 0,
        "the seeds exercise both sides: {} with a read judged for convergence, {} without",
        sides.0,
        sides.1
    );
}

#[test]
fn the_verdict_does_not_depend_on_the_clock_a_history_was_written_on() {
    // Instants compare only by order: stretching every instant by a different amount per position,
    // order kept, changes nothing the checker says about the never-converging recording.
    let model = billing_model();
    let stuck = Billing::with_lag(NEVER);
    let logical = through_the_reader(
        &model,
        &sessions::record(&model, &Atomic(&stuck), &stuck, &eventual_workload(), 3)
            .expect("recorded"),
    );
    let mut stretched = logical.clone();
    let stretch = |at: u64| at * at * 1_000 + 7;
    for operation in &mut stretched.operations {
        operation.invoked_at = stretch(operation.invoked_at);
        operation.returned_at = operation.returned_at.map(stretch);
    }
    let stretched = through_the_reader(&model, &stretched);
    let first = linearize::check(&model, &logical, DEFAULT_BUDGET).expect("checked");
    let second = linearize::check(&model, &stretched, DEFAULT_BUDGET).expect("checked");
    assert_eq!(first.verdict, second.verdict);
    assert_eq!(first.read, second.read);
    assert_eq!(first.not_judged, second.not_judged);
}

// ---- read your writes -------------------------------------------------------------------------

/// Two invoices created in the prefix; each client issues one and then reads the outstanding list.
fn session_workload() -> sessions::Workload {
    faulty::stale_read_workload()
}

#[test]
fn a_read_your_writes_read_of_the_reference_is_judged_and_passes() {
    let model = billing_model();
    for seed in 0..16 {
        let reference = Billing::new();
        let history = through_the_reader(
            &model,
            &sessions::record(
                &model,
                &Atomic(&reference),
                &reference,
                &session_workload(),
                seed,
            )
            .expect("recorded"),
        );
        assert_eq!(reads_of(&history, OUTSTANDING).len(), 2);
        let checked = linearize::check(&model, &history, DEFAULT_BUDGET).expect("checked");
        assert_eq!(
            checked.verdict,
            Verdict::Linearizable,
            "seed {seed}: {checked:?}"
        );
        assert!(checked.not_judged.is_empty(), "{:?}", checked.not_judged);
    }
}

#[test]
fn a_read_that_leaves_out_the_clients_own_write_is_a_stale_read_naming_both() {
    let model = billing_model();
    let reference = Billing::new();
    let mut history = through_the_reader(
        &model,
        &sessions::record(
            &model,
            &Atomic(&reference),
            &reference,
            &session_workload(),
            0,
        )
        .expect("recorded"),
    );
    // Client 1's read, with the invoice client 1 itself issued taken out of its answer.
    let issued = history
        .operations
        .iter()
        .find(|operation| {
            operation.client == 1 && operation.command.as_str() == "billing.invoice.IssueInvoice"
        })
        .expect("client 1 issues")
        .subject_key
        .clone();
    let read = history
        .operations
        .iter_mut()
        .find(|operation| operation.client == 1 && operation.command.as_str() == OUTSTANDING)
        .expect("client 1 reads");
    let rows = read.rows.as_mut().expect("the read records its rows");
    assert!(
        rows.contains(&issued),
        "the reference shows the client's own write"
    );
    rows.retain(|row| *row != issued);
    let read_id = read.operation_id.as_str().to_owned();
    let history = through_the_reader(&model, &history);

    let checked = linearize::check(&model, &history, DEFAULT_BUDGET).expect("checked");
    assert_eq!(checked.verdict, Verdict::Violation);
    let violation = checked.read.expect("the violation names a read");
    assert_eq!(violation.operation_id, read_id);
    assert_eq!(violation.client, 1);
    assert_eq!(violation.anomaly, Anomaly::StaleRead);
    assert_eq!(violation.consistency, "read_your_writes");
    assert_eq!(violation.subject_key, issued);
    assert_eq!(checked.subject_key.as_deref(), Some(issued.as_str()));
}

#[test]
fn a_row_no_write_produced_is_a_future_read() {
    let model = billing_model();
    let reference = Billing::new();
    let mut history = sessions::record(
        &model,
        &Atomic(&reference),
        &reference,
        &session_workload(),
        0,
    )
    .expect("recorded");
    let read = history
        .operations
        .iter_mut()
        .find(|operation| operation.command.as_str() == OUTSTANDING)
        .expect("a read");
    read.rows
        .as_mut()
        .expect("rows")
        .push("00000000-0000-4000-8000-0000000fffff".to_owned());
    let history = through_the_reader(&model, &history);
    let checked = linearize::check(&model, &history, DEFAULT_BUDGET).expect("checked");
    assert_eq!(checked.verdict, Verdict::Violation);
    let violation = checked.read.expect("a read violation");
    assert_eq!(violation.anomaly, Anomaly::FutureRead);
    assert_eq!(
        violation.subject_key,
        "00000000-0000-4000-8000-0000000fffff"
    );
}

#[test]
fn a_read_listing_one_instance_twice_is_a_duplicate_row() {
    let model = billing_model();
    let reference = Billing::new();
    let mut history = sessions::record(
        &model,
        &Atomic(&reference),
        &reference,
        &session_workload(),
        0,
    )
    .expect("recorded");
    let read = history
        .operations
        .iter_mut()
        .find(|operation| {
            operation.command.as_str() == OUTSTANDING
                && operation.rows.as_ref().is_some_and(|rows| !rows.is_empty())
        })
        .expect("a read with a row");
    let rows = read.rows.as_mut().expect("rows");
    let twice = rows[0].clone();
    rows.push(twice.clone());
    let read_id = read.operation_id.as_str().to_owned();
    let history = through_the_reader(&model, &history);
    let checked = linearize::check(&model, &history, DEFAULT_BUDGET).expect("checked");
    assert_eq!(checked.verdict, Verdict::Violation);
    let violation = checked.read.expect("a read violation");
    assert_eq!(violation.anomaly, Anomaly::DuplicateRow);
    assert_eq!(violation.subject_key, twice);
    assert_eq!(violation.operation_id, read_id);
}

// ---- what is not judged ------------------------------------------------------------------------

#[test]
fn a_read_that_records_no_rows_is_listed_with_its_reason_and_judges_nothing() {
    let model = billing_model();
    let reference = Billing::new();
    let mut history = sessions::record(
        &model,
        &Atomic(&reference),
        &reference,
        &session_workload(),
        0,
    )
    .expect("recorded");
    for operation in &mut history.operations {
        if operation.command.as_str() == OUTSTANDING {
            operation.rows = None;
        }
    }
    let history = through_the_reader(&model, &history);
    let checked = linearize::check(&model, &history, DEFAULT_BUDGET).expect("checked");
    assert_eq!(checked.verdict, Verdict::Linearizable);
    assert_eq!(checked.not_judged.len(), 2);
    for read in &checked.not_judged {
        assert_eq!(read.consistency, "read_your_writes");
        assert!(
            read.reason.contains("rows"),
            "the reason says what is missing: {}",
            read.reason
        );
    }
}

// ---- the format -------------------------------------------------------------------------------

#[test]
fn a_reads_rows_survive_the_reader_and_a_history_without_them_still_reads() {
    let model = billing_model();
    let reference = Billing::new();
    let recorded = sessions::record(
        &model,
        &Atomic(&reference),
        &reference,
        &session_workload(),
        0,
    )
    .expect("recorded");
    let read = through_the_reader(&model, &recorded);
    assert_eq!(read, recorded, "rows round-trip through the reader");
    let text = serde_json::to_string(&recorded).expect("serializes");
    assert!(text.contains("\"rows\""));
    let issue = recorded
        .operations
        .iter()
        .find(|operation| operation.command.as_str() == "billing.invoice.IssueInvoice")
        .expect("an issue");
    let written = serde_json::to_value(issue).expect("serializes");
    assert!(
        written.get("rows").is_none(),
        "a command writes no `rows`, so an `ess-history/1` document without the field is \
         unchanged: {written}"
    );
}

#[test]
fn rows_on_an_operation_that_never_answered_are_refused_by_name() {
    let model = billing_model();
    let reference = Billing::new();
    let mut history = sessions::record(
        &model,
        &Atomic(&reference),
        &reference,
        &session_workload(),
        0,
    )
    .expect("recorded");
    let read = history
        .operations
        .iter_mut()
        .find(|operation| operation.command.as_str() == OUTSTANDING)
        .expect("a read");
    read.completion = history::Completion::Indeterminate;
    read.returned_at = None;
    read.outcome = None;
    let id = read.operation_id.as_str().to_owned();
    let bytes = serde_json::to_vec(&history).expect("serializes");
    let refused = history::read(&bytes, &SuiteProvenance::of(&model).spec_digest)
        .expect_err("an `Indeterminate` operation carrying `rows` is refused");
    assert_eq!(refused.code(), "history.indeterminate-with-rows");
    assert_eq!(
        refused,
        HistoryRefusal::IndeterminateWithRows { operation_id: id }
    );
}

// ---- an identity no row carries (`absent:`, ess/25, beyond10x/ess#533) --------------------------

/// How [`AbsentFault`] rewrites the rows a read of an unstored identity answers.
type RowFault = fn(&mut Vec<ess_conformance::target::ViewRow>);

/// The interpreter, with each read of an identity in `unstored` answered as `fault` rewrites it.
struct AbsentFault {
    inner: ess_conformance::interpret::Interpreted,
    fault: RowFault,
    unstored: std::collections::BTreeSet<Node>,
}

/// `suite` run against `target`, admitted first.
fn run_suite<T: ess_conformance::target::ConformanceTarget>(
    suite: &ess_conformance::ConformanceSuite,
    target: &T,
) -> ess_conformance::runner::ExecutedRun {
    let input = ess_conformance::AdmittedSuite::from_suite(suite).unwrap();
    ess_conformance::Runner::for_suite(input.suite()).run_admitted(&input, target)
}

/// The ids of the scenarios of `suite` that read `FlagById` and require its declared default row:
/// the requested `id`, `paused` false, `state` `Set`, and `note`, which the row leaves out, `null`.
/// Sorted.
fn default_row_reads(suite: &ess_conformance::ConformanceSuite) -> Vec<String> {
    use ess_conformance::scenario::{ScenarioStep, ScenarioValue, ViewExpectation};
    let mut reading: Vec<String> = suite
        .scenarios
        .iter()
        .filter(|(_, scenario)| {
            scenario.steps.windows(2).any(|pair| {
                matches!(
                    pair,
                    [
                        ScenarioStep::QueryView { params, .. },
                        ScenarioStep::ExpectView {
                            expectation: ViewExpectation::Contains { fields },
                            ..
                        },
                    ] if params.get("id").is_some_and(|id| matches!(id, ScenarioValue::Literal { .. }))
                        && fields.get("paused") == Some(&ScenarioValue::literal(Node::Bool(false)))
                        && fields.get("state")
                            == Some(&ScenarioValue::literal(Node::Text("Set".into())))
                        && fields.get("id") == params.get("id")
                        && fields.get("note") == Some(&ScenarioValue::literal(Node::Null))
                )
            })
        })
        .map(|(id, _)| id.to_string())
        .collect();
    reading.sort();
    reading
}

/// The identities the default-row reads of `suite` send, which no scenario stores.
fn unstored_identities(
    suite: &ess_conformance::ConformanceSuite,
) -> std::collections::BTreeSet<Node> {
    use ess_conformance::scenario::{ScenarioStep, ScenarioValue, ViewExpectation};
    suite
        .scenarios
        .values()
        .flat_map(|scenario| scenario.steps.windows(2))
        .filter_map(|pair| match pair {
            [ScenarioStep::QueryView { params, .. }, ScenarioStep::ExpectView {
                expectation: ViewExpectation::Contains { fields },
                ..
            }] if fields.get("id") == params.get("id") => match params.get("id") {
                Some(ScenarioValue::Literal { value }) => Some(value.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

impl ess_conformance::target::ConformanceTarget for AbsentFault {
    fn identity(
        &self,
    ) -> Result<ess_conformance::target::ImplementationIdentity, ess_conformance::target::TargetError>
    {
        Ok(ess_conformance::target::ImplementationIdentity::new(
            "absent-fault",
            "1",
        ))
    }
    fn begin_scenario(
        &self,
        scenario: &ess_conformance::target::ScenarioContext,
    ) -> Result<(), ess_conformance::target::TargetError> {
        self.inner.begin_scenario(scenario)
    }
    fn end_scenario(
        &self,
        scenario: &ess_conformance::target::ScenarioContext,
    ) -> Result<(), ess_conformance::target::TargetError> {
        self.inner.end_scenario(scenario)
    }
    fn execute_command(
        &self,
        request: ess_conformance::target::SemanticCommandRequest,
    ) -> Result<ess_conformance::target::SemanticCommandResult, ess_conformance::target::TargetError>
    {
        self.inner.execute_command(request)
    }
    fn query_view(
        &self,
        request: ess_conformance::target::SemanticViewRequest,
    ) -> Result<ess_conformance::target::SemanticViewResult, ess_conformance::target::TargetError>
    {
        let requested = request.params.get("id").cloned();
        let mut result = self.inner.query_view(request)?;
        if requested.is_some_and(|id| self.unstored.contains(&id)) {
            (self.fault)(&mut result.rows);
        }
        Ok(result)
    }
    fn observe_events(
        &self,
        request: ess_conformance::target::EventObservationRequest,
    ) -> Result<Vec<ess_conformance::target::ObservedEvent>, ess_conformance::target::TargetError>
    {
        self.inner.observe_events(request)
    }
    fn configure_external_outcome(
        &self,
        request: ess_conformance::target::ExternalOutcomeControl,
    ) -> Result<(), ess_conformance::target::TargetError> {
        self.inner.configure_external_outcome(request)
    }
    fn redeliver_event(
        &self,
        request: ess_conformance::target::RedeliveryRequest,
    ) -> Result<(), ess_conformance::target::TargetError> {
        self.inner.redeliver_event(request)
    }
}

/// Synthesis reads `FlagById` for an identity no scenario stores and requires the declared default
/// row: the interpreter passes, and a target answering no row there, or the default row with
/// `paused` set, fails exactly the scenarios that read it.
#[test]
fn synthesis_reads_an_unstored_identity_and_expects_the_declared_answer() {
    use ess_conformance::report::Status;
    let source = include_str!("fixtures/view-absent-row.yaml");
    let specification = Specification::assemble([(
        Source::new("view-absent-row.yaml"),
        RawSpecFile::parse(source).unwrap(),
    )])
    .unwrap();
    let ir = compile(&specification, &SourceMap::new()).unwrap();
    let synthesis = ess_conformance::synthesize(&ir);
    let reading = default_row_reads(&synthesis.suite);
    assert!(
        !reading.is_empty(),
        "some scenario reads the default row: {:#?}",
        synthesis.suite.scenarios
    );
    let unstored = unstored_identities(&synthesis.suite);
    assert!(!unstored.is_empty());
    let correct = run_suite(
        &synthesis.suite,
        &ess_conformance::interpret::Interpreted::for_model(ir.clone()),
    );
    let failing: Vec<_> = correct
        .scenarios
        .iter()
        .filter(|scenario| scenario.status != Status::Passed)
        .collect();
    assert!(failing.is_empty(), "{failing:#?}");
    let faults: [(&str, RowFault); 2] = [
        ("no row", |rows| rows.clear()),
        ("paused set", |rows| {
            for row in rows {
                row.insert("paused".into(), Node::Bool(true));
            }
        }),
    ];
    for (what, fault) in faults {
        let report = run_suite(
            &synthesis.suite,
            &AbsentFault {
                inner: ess_conformance::interpret::Interpreted::for_model(ir.clone()),
                fault,
                unstored: unstored.clone(),
            },
        );
        let mut failed: Vec<String> = report
            .scenarios
            .iter()
            .filter(|scenario| scenario.status == Status::Failed)
            .map(|scenario| scenario.scenario.to_string())
            .collect();
        failed.sort();
        assert_eq!(failed, reading, "a target answering {what} fails the reads");
    }
}

/// Adversary pass 1 for the absent-row view (`absent:`, ess/25, beyond10x/ess#533): what the
/// synthesized suite does not hold a target to, and models around the fixture whose suite the
/// interpreter itself does not pass.
mod adversary_m5_pass1 {
    use super::*;
    use ess_conformance::report::Status;

    const FLAGS: &str = include_str!("fixtures/view-absent-row.yaml");
    const ROW: &str = "    absent:\n      row: {paused: false, level: 0, state: Set}\n";

    fn replaced(text: &str, from: &str, to: &str) -> String {
        let out = text.replace(from, to);
        assert_ne!(out, text, "`{from}` is in the text");
        out
    }

    fn model(text: &str) -> EssIr {
        let specification = Specification::assemble([(
            Source::new("view-absent-row.yaml"),
            RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}\n{text}")),
        )])
        .unwrap_or_else(|errors| panic!("{errors}\n{text}"));
        compile(&specification, &SourceMap::new()).unwrap_or_else(|errors| panic!("{errors}"))
    }

    /// The ids of the scenarios that did not pass on `target`, with their status.
    fn not_passing<T: ess_conformance::target::ConformanceTarget>(
        suite: &ess_conformance::ConformanceSuite,
        target: &T,
    ) -> Vec<String> {
        let mut out: Vec<String> = run_suite(suite, target)
            .scenarios
            .iter()
            .filter(|scenario| scenario.status != Status::Passed)
            .map(|scenario| format!("{} {:?}", scenario.scenario, scenario.status))
            .collect();
        out.sort();
        out
    }

    /// The scenarios failing on the interpreter with each read of an unstored identity rewritten
    /// by `fault`.
    fn failing_under(ir: &EssIr, fault: RowFault) -> Vec<String> {
        let synthesis = ess_conformance::synthesize(ir);
        let report = run_suite(
            &synthesis.suite,
            &AbsentFault {
                inner: ess_conformance::interpret::Interpreted::for_model(ir.clone()),
                fault,
                unstored: unstored_identities(&synthesis.suite),
            },
        );
        let mut failed: Vec<String> = report
            .scenarios
            .iter()
            .filter(|scenario| scenario.status == Status::Failed)
            .map(|scenario| scenario.scenario.to_string())
            .collect();
        failed.sort();
        failed
    }

    /// The default row leaves `note` out, so it is absent there (`read-api-view-idioms.md`, "An
    /// identity no row carries": "every other field is absent"). A target that fills it with a
    /// value answers a row the specification does not, and the suite must fail it.
    #[test]
    fn a_target_filling_the_left_out_optional_field_fails_the_default_row_reads() {
        let ir = model(FLAGS);
        let reading = default_row_reads(&ess_conformance::synthesize(&ir).suite);
        assert!(!reading.is_empty(), "some scenario reads the default row");
        let failed = failing_under(&ir, |rows| {
            for row in rows {
                row.insert("note".into(), Node::Text("set by nobody".into()));
            }
        });
        assert_eq!(
            failed, reading,
            "a default row carrying `note` is not the declared one"
        );
    }

    /// Flags created from a caller-supplied `id` (with an `existing_instance` refusal), and a
    /// `Pause` refusing an unknown flag (`unknown_instance`): the synthesized suite still reads the
    /// default row, and the interpreter, which answers it, passes every scenario.
    #[test]
    fn the_interpreter_passes_its_suite_where_commands_refuse_an_unknown_or_existing_flag() {
        let text = replaced(
            &replaced(
                &replaced(
                    FLAGS,
                    "      - {name: level, type: Integer}\n    outcomes:\n      - name: set\n",
                    "      - {name: id, type: demo.status.FlagId}\n      - {name: level, type: \
                     Integer}\n    outcomes:\n      - name: set\n",
                ),
                "payload: {demo.status.FlagSet: {id: {generated: true}}}\n",
                "payload: {demo.status.FlagSet: {id: input.id}}\n      - {name: taken, \
                 existing_instance: true, error: demo.status.NotSet}\n",
            ),
            "      - {name: not-set, wrong_state: true, error: demo.status.NotSet}\n",
            "      - {name: not-set, wrong_state: true, error: demo.status.NotSet}\n      - \
             {name: unknown, unknown_instance: true, error: demo.status.NotSet}\n",
        );
        let ir = model(&text);
        let synthesis = ess_conformance::synthesize(&ir);
        assert!(
            !default_row_reads(&synthesis.suite).is_empty(),
            "{:#?}",
            synthesis.refusals
        );
        let failing = not_passing(
            &synthesis.suite,
            &ess_conformance::interpret::Interpreted::for_model(ir.clone()),
        );
        assert!(failing.is_empty(), "{failing:#?}");
    }

    /// `Optional` fields of other shapes given literals in the default row: a `Decimal` and an
    /// enum (a `Timestamp` has no literal, as in `sets:`). The interpreter answers them and passes its suite, and a
    /// target answering a different `amount` fails the reads.
    #[test]
    fn literals_of_every_scalar_shape_round_trip_through_the_suite() {
        let fields = "      - {name: amount, type: 'Optional<Decimal>'}\n      - {name: colour, \
                      type: 'Optional<demo.status.Colour>'}\n";
        let text = replaced(
            &replaced(
                &replaced(
                    &replaced(
                        FLAGS,
                        "  - {name: demo.status.FlagId, kind: newtype, of: Uuid}\n",
                        "  - {name: demo.status.FlagId, kind: newtype, of: Uuid}\n  - {name: \
                         demo.status.Colour, kind: enum, variants: [red, blue]}\n",
                    ),
                    "      - {name: note, type: 'Optional<String>'}\n    lifecycle:",
                    &format!(
                        "      - {{name: note, type: 'Optional<String>'}}\n{fields}    lifecycle:"
                    ),
                ),
                "      - {name: note, type: 'Optional<String>'}\n    absent:",
                &format!("      - {{name: note, type: 'Optional<String>'}}\n{fields}    absent:"),
            ),
            ROW,
            "    absent:\n      row: {paused: false, level: 0, state: Set, amount: 1.50, colour: \
             blue}\n",
        );
        let ir = model(&text);
        let synthesis = ess_conformance::synthesize(&ir);
        let reading = default_row_reads(&synthesis.suite);
        assert!(!reading.is_empty(), "{:#?}", synthesis.refusals);
        let failing = not_passing(
            &synthesis.suite,
            &ess_conformance::interpret::Interpreted::for_model(ir.clone()),
        );
        assert!(failing.is_empty(), "{failing:#?}");
        let failed = failing_under(&ir, |rows| {
            for row in rows {
                row.insert("amount".into(), Node::Number(Number::new(2.0).unwrap()));
            }
        });
        assert_eq!(failed, reading, "a wrong `amount` fails the reads");
    }

    /// A union of unit variants names one of a fixed set, as an enum does. Where the default row may
    /// hold one, synthesis reads it rather than refusing the view's whole default-row check.
    #[test]
    fn a_unit_union_literal_the_domain_admits_is_read_by_synthesis() {
        let field = "      - {name: mode, type: 'Optional<demo.status.Mode>'}\n";
        let text = replaced(
            &replaced(
                &replaced(
                    &replaced(
                        FLAGS,
                        "  - {name: demo.status.FlagId, kind: newtype, of: Uuid}\n",
                        "  - {name: demo.status.FlagId, kind: newtype, of: Uuid}\n  - {name: \
                         demo.status.Mode, kind: union, tag: kind, variants: {On: ~, Off: ~}}\n",
                    ),
                    "      - {name: note, type: 'Optional<String>'}\n    lifecycle:",
                    &format!(
                        "      - {{name: note, type: 'Optional<String>'}}\n{field}    lifecycle:"
                    ),
                ),
                "      - {name: note, type: 'Optional<String>'}\n    absent:",
                &format!("      - {{name: note, type: 'Optional<String>'}}\n{field}    absent:"),
            ),
            ROW,
            "    absent:\n      row: {paused: false, level: 0, state: Set, mode: On}\n",
        );
        let parsed = RawSpecFile::parse(&text).unwrap_or_else(|error| panic!("{error}"));
        let Ok(specification) =
            Specification::assemble([(Source::new("view-absent-row.yaml"), parsed)])
        else {
            // Refused where it is written: consistent, nothing for synthesis to read.
            return;
        };
        let ir = compile(&specification, &SourceMap::new()).unwrap();
        let synthesis = ess_conformance::synthesize(&ir);
        assert!(
            !default_row_reads(&synthesis.suite).is_empty(),
            "the domain admits `mode: On` and synthesis reads no default row: {:#?}",
            synthesis.refusals
        );
    }

    /// An `Optional` identity parameter: a read that leaves it out requests no identity, so it
    /// cannot be "an identity no row carries". The domain refuses `absent:` over such a parameter
    /// at the key, and the same view without `absent:` stays admitted and answers that read.
    #[test]
    fn an_optional_identity_parameter_under_absent_is_refused() {
        use ess_conformance::target::{ConformanceTarget, Deadline, SemanticViewRequest};
        use ess_primitives::{consistency::QueryConsistency, ids::CorrelationId, time::Timestamp};
        let text = replaced(
            FLAGS,
            "params: [{name: id, type: demo.status.FlagId}]",
            "params: [{name: id, type: 'Optional<demo.status.FlagId>'}]",
        );
        // The same view without `absent:` answers a read leaving `id` out: the refusal is the key's.
        let without =
            ess_conformance::interpret::Interpreted::for_model(model(&replaced(&text, ROW, "")))
                .query_view(SemanticViewRequest {
                    view: "demo.status.FlagById".parse().unwrap(),
                    caller: None,
                    params: BTreeMap::new(),
                    consistency: QueryConsistency::Current,
                    correlation: CorrelationId::new("absent-optional").unwrap(),
                    deadline: Deadline::at(Timestamp::from_epoch_millis(0)),
                });
        assert!(without.is_ok(), "{without:?}");
        let refused = Specification::assemble([(
            Source::new("view-absent-row.yaml"),
            RawSpecFile::parse(&text).unwrap(),
        )])
        .map(|_| ())
        .expect_err("`absent:` over an `Optional` identity parameter is refused")
        .to_string();
        let lines: Vec<&str> = refused
            .lines()
            .filter(|line| line.starts_with('['))
            .collect();
        assert_eq!(
            lines,
            [
                "[conflicting_declaration] view.demo.status.FlagById.absent: \
              `demo.status.FlagById` declares `absent:`, and its identity parameter `id` is \
              `Optional<demo.status.FlagId>`: a read leaving it out requests no identity, so the \
              default row has none to hold (hint: declare `id` without `Optional`, or drop \
              `absent:`)"
            ],
            "{refused}"
        );
    }

    /// A default row the domain admits is one the model's own interpreter answers: `code` is a
    /// newtype of `String` drawn from `ab`, and the row gives it `xyz`. Either the document is
    /// refused at `absent.row.code`, or a read of an unstored identity is answered.
    #[test]
    fn an_admitted_default_row_is_one_the_interpreter_answers() {
        use ess_conformance::target::{ConformanceTarget, Deadline, SemanticViewRequest};
        use ess_primitives::{consistency::QueryConsistency, ids::CorrelationId, time::Timestamp};
        let field = "      - {name: code, type: 'Optional<demo.status.Code>'}\n";
        let text = replaced(
            &replaced(
                &replaced(
                    &replaced(
                        FLAGS,
                        "  - {name: demo.status.FlagId, kind: newtype, of: Uuid}\n",
                        "  - {name: demo.status.FlagId, kind: newtype, of: Uuid}\n  - {name: \
                         demo.status.Code, kind: newtype, of: String, alphabet: \"ab\"}\n",
                    ),
                    "      - {name: note, type: 'Optional<String>'}\n    lifecycle:",
                    &format!(
                        "      - {{name: note, type: 'Optional<String>'}}\n{field}    lifecycle:"
                    ),
                ),
                "      - {name: note, type: 'Optional<String>'}\n    absent:",
                &format!("      - {{name: note, type: 'Optional<String>'}}\n{field}    absent:"),
            ),
            ROW,
            "    absent:\n      row: {paused: false, level: 0, state: Set, code: xyz}\n",
        );
        let parsed = RawSpecFile::parse(&text).unwrap();
        let Ok(specification) =
            Specification::assemble([(Source::new("view-absent-row.yaml"), parsed)])
        else {
            return;
        };
        let ir = compile(&specification, &SourceMap::new()).unwrap();
        let target = ess_conformance::interpret::Interpreted::for_model(ir);
        let answer = target.query_view(SemanticViewRequest {
            view: "demo.status.FlagById".parse().unwrap(),
            caller: None,
            params: BTreeMap::from([(
                "id".into(),
                Node::Text("00000000-0000-4000-8000-0000000005aa".into()),
            )]),
            consistency: QueryConsistency::Current,
            correlation: CorrelationId::new("absent-alphabet").unwrap(),
            deadline: Deadline::at(Timestamp::from_epoch_millis(0)),
        });
        assert!(
            answer.is_ok(),
            "the domain admits `code: xyz` and the interpreter cannot answer the default row: \
             {answer:?}"
        );
    }
}

// ---- a creation the target executed and then lost the answer of ---------------------------------

const LOST_EMAIL: &str = "lost@example.com";

/// A target that executes every command, and for a creation addressed to [`LOST_EMAIL`] answers
/// with an error after executing it, `executions` times over.
struct LosesTheAnswer<'t> {
    inner: &'t Billing,
    executions: usize,
}

impl Interleaved for LosesTheAnswer<'_> {
    type Pending = SemanticCommandRequest;

    fn invoke(&self, request: SemanticCommandRequest) -> Self::Pending {
        request
    }

    fn complete(&self, pending: Self::Pending) -> Result<SemanticCommandResult, TargetError> {
        let lost = pending.input.get("customer_email").and_then(Node::as_text) == Some(LOST_EMAIL);
        if !lost {
            return self.inner.execute_command(pending);
        }
        for _ in 0..self.executions {
            let _ = self.inner.execute_command(pending.clone());
        }
        Err(TargetError::unavailable(
            "CreateInvoice",
            "the answer was lost after the call executed",
        ))
    }
}

fn lost_creation() -> Call {
    let mut call = create();
    call.input.insert(
        "customer_email".to_owned(),
        Node::Text(LOST_EMAIL.to_owned()),
    );
    call
}

/// One client creates and never hears the answer; another reads the invoices.
fn lost_creation_workload() -> sessions::Workload {
    sessions::Workload {
        prefix: Vec::new(),
        clients: vec![
            vec![Act::Call(lost_creation())],
            vec![Act::Read(INVOICE_BY_ID.to_owned())],
        ],
    }
}

/// The reference's views, remembering each `InvoiceById` answer as the identities it listed, before
/// the recorder writes the read.
struct Observing<'t> {
    inner: &'t Billing,
    answered: RefCell<Vec<Vec<String>>>,
}

impl ConformanceTarget for Observing<'_> {
    fn identity(&self) -> Result<ImplementationIdentity, TargetError> {
        Ok(ImplementationIdentity::new("observing-views", "1"))
    }
    fn begin_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError> {
        self.inner.begin_scenario(scenario)
    }
    fn end_scenario(&self, scenario: &ScenarioContext) -> Result<(), TargetError> {
        self.inner.end_scenario(scenario)
    }
    fn execute_command(
        &self,
        request: SemanticCommandRequest,
    ) -> Result<SemanticCommandResult, TargetError> {
        self.inner.execute_command(request)
    }
    fn query_view(&self, request: SemanticViewRequest) -> Result<SemanticViewResult, TargetError> {
        let result = self.inner.query_view(request)?;
        self.answered.borrow_mut().push(
            result
                .rows
                .iter()
                .filter_map(|row| row.get("invoice_id").and_then(Node::as_text))
                .map(str::to_owned)
                .collect(),
        );
        Ok(result)
    }
    fn observe_events(
        &self,
        request: EventObservationRequest,
    ) -> Result<Vec<ObservedEvent>, TargetError> {
        self.inner.observe_events(request)
    }
    fn configure_external_outcome(
        &self,
        request: ExternalOutcomeControl,
    ) -> Result<(), TargetError> {
        self.inner.configure_external_outcome(request)
    }
    fn redeliver_event(&self, request: RedeliveryRequest) -> Result<(), TargetError> {
        self.inner.redeliver_event(request)
    }
}

/// One seed of the lost-creation workload: the model, the history as the reader admits it, and the
/// identities the view answered the one read with, before the recorder left any out.
struct LostCreationRun {
    model: EssIr,
    history: History,
    answered: Vec<String>,
}

fn record_losing(executions: usize, seed: u64) -> LostCreationRun {
    let model = billing_model();
    let reference = Billing::with_lag(0);
    let target = LosesTheAnswer {
        inner: &reference,
        executions,
    };
    let views = Observing {
        inner: &reference,
        answered: RefCell::new(Vec::new()),
    };
    let recorded = sessions::record(&model, &target, &views, &lost_creation_workload(), seed)
        .expect("recorded");
    let history = through_the_reader(&model, &recorded);
    let mut answers = views.answered.into_inner();
    assert_eq!(answers.len(), 1, "the workload has one read");
    LostCreationRun {
        model,
        history,
        answered: answers.remove(0),
    }
}

fn written_rows(run: &LostCreationRun) -> Vec<String> {
    reads_of(&run.history, INVOICE_BY_ID)[0]
        .rows
        .clone()
        .expect("rows")
}

#[test]
fn a_read_that_shows_the_row_of_a_creation_whose_answer_was_lost_is_not_a_future_read() {
    let mut showed = 0;
    for seed in 0..32 {
        let run = record_losing(1, seed);
        let creation = run
            .history
            .operations
            .iter()
            .find(|operation| operation.command.as_str().ends_with("CreateInvoice"))
            .expect("the creation");
        assert_eq!(creation.completion, Completion::Indeterminate);
        assert_eq!(creation.subject_key, "");
        let read = reads_of(&run.history, INVOICE_BY_ID)[0];
        assert!(
            creation.invoked_at < read.returned_at.expect("answered") || run.answered.is_empty(),
            "seed {seed}: the view showed a row before its creation was invoked"
        );
        if run.answered.len() == 1 {
            showed += 1;
            assert_eq!(written_rows(&run), Vec::<String>::new(), "seed {seed}");
        }
        let checked = linearize::check(&run.model, &run.history, DEFAULT_BUDGET).expect("checked");
        assert_eq!(
            checked.verdict,
            Verdict::Linearizable,
            "seed {seed}: {checked:?}"
        );
        assert!(checked.read.is_none(), "seed {seed}: {checked:?}");
    }
    assert!(
        showed > 0,
        "no seed's read showed the lost creation's row, so the case says nothing"
    );
}

#[test]
fn a_row_no_operation_and_no_lost_creation_accounts_for_is_still_a_future_read() {
    let mut reported = 0;
    for seed in 0..32 {
        let run = record_losing(2, seed);
        let read = reads_of(&run.history, INVOICE_BY_ID)[0];
        if read.rows.as_ref().is_some_and(|rows| !rows.is_empty()) {
            let checked =
                linearize::check(&run.model, &run.history, DEFAULT_BUDGET).expect("checked");
            let violation = checked.read.expect("the second row is a future read");
            assert_eq!(violation.anomaly, Anomaly::FutureRead, "seed {seed}");
            reported += 1;
        }
    }
    assert!(
        reported > 0,
        "no seed showed a row, so the case says nothing"
    );
}

// ---- one history shape, written by the Go explorer, the TypeScript explorer and the recorder ------

const PARITY_GO: &str = r#"package essconform

import (
	"encoding/json"
	"os"
	"testing"
)

type parityCase struct {
	Name string   `json:"name"`
	Rows []string `json:"rows"`
}

func TestLostCreationParity(t *testing.T) {
	raw, err := os.ReadFile("parity-cases.json")
	if err != nil {
		t.Fatal(err)
	}
	var cases []parityCase
	if err := json.Unmarshal(raw, &cases); err != nil {
		t.Fatal(err)
	}
	written := map[string]json.RawMessage{}
	for _, c := range cases {
		operations := []exploreOperation{
			{client: 0, command: "billing.invoice.CreateInvoice", invokedAt: 1, creates: "billing.invoice.Invoice"},
			{client: 1, command: "billing.invoice.InvoiceById", invokedAt: 2, returnedAt: 3, returned: true, outcome: "read", source: "billing.invoice.Invoice", rows: c.Rows},
		}
		written[c.Name] = json.RawMessage(exploreHistoryBytes("digest", 1, 2, operations))
	}
	out, err := json.Marshal(written)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile("parity-go.json", out, 0600); err != nil {
		t.Fatal(err)
	}
}
"#;

const PARITY_TS: &str = r"
import { historyText } from './dist/explore.js';
import fs from 'node:fs';
const cases = JSON.parse(fs.readFileSync('parity-cases.json', 'utf8'));
const written = {};
for (const c of cases) {
  written[c.name] = JSON.parse(historyText('digest', 1, 2, [
    { client: 0, command: 'billing.invoice.CreateInvoice', subjectKey: '', invokedAt: 1, retryOf: 0, creates: 'billing.invoice.Invoice', source: '' },
    { client: 1, command: 'billing.invoice.InvoiceById', subjectKey: '', invokedAt: 2, returnedAt: 3, outcome: 'read', retryOf: 0, creates: '', source: 'billing.invoice.Invoice', rows: c.rows },
  ]));
}
fs.writeFileSync('parity-ts.json', JSON.stringify(written));
";

fn run_tool(command: &mut Command) {
    let output = command
        .output()
        .expect("a required runtime tool (go, tsc, node) is installed");
    assert!(
        output.status.success(),
        "{command:?}\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write_file(root: &Path, path: &str, bytes: impl AsRef<[u8]>) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("a directory");
    std::fs::write(file, bytes).expect("writable");
}

/// What a history written by an explorer holds as the one read's `rows`.
fn rows_of_written(history: &Value) -> Vec<String> {
    let reads: Vec<&Value> = history["operations"]
        .as_array()
        .expect("operations")
        .iter()
        .filter(|operation| operation["command"] == INVOICE_BY_ID)
        .collect();
    assert_eq!(reads.len(), 1, "{history}");
    serde_json::from_value(reads[0]["rows"].clone()).expect("the read is written with rows")
}

/// The Go explorer's and the TypeScript explorer's own history writers are given the operations
/// of the shape: a creation of the view's entity invoked before a read returned and never
/// answered, and that read, answering what the recorder's own view answered. The recorder writes
/// the same shape from a target that executes the creation and loses its answer.
///
/// Both emitted packages are built, so a missing `go`, `tsc` or `node` fails here and never
/// skips: a skipped case proves nothing.
#[test]
fn the_go_explorer_the_typescript_explorer_and_the_recorder_write_equal_rows_for_a_lost_creation() {
    let mut cases = Vec::new();
    let mut recorded = BTreeMap::new();
    for (name, executions) in [("one-row", 1_usize), ("two-rows", 2)] {
        let run = (0..64)
            .map(|seed| record_losing(executions, seed))
            .find(|run| run.answered.len() == executions)
            .unwrap_or_else(|| panic!("{name}: no seed's read showed {executions} row(s)"));
        cases.push(json!({"name": name, "rows": run.answered}));
        recorded.insert(name, (run.answered.clone(), written_rows(&run)));
    }
    let model = billing_model();
    let suite = ess_conformance::synthesize(&model).suite;
    let root = support_scratch::Scratch::adopt(
        std::env::temp_dir().join(format!("ess-lost-creation-parity-{}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&root);
    let go = root.join("go");
    let ts = root.join("ts");
    for artifact in ess_conformance::go::emit_with_model(&suite, &model).expect("a Go package") {
        write_file(&go, &artifact.path, artifact.contents);
    }
    for artifact in
        ess_conformance::ts::emit_with_model(&suite, &model).expect("a TypeScript package")
    {
        write_file(&ts, &artifact.path, artifact.contents);
    }
    let cases = serde_json::to_vec(&cases).expect("cases");
    write_file(&go, "go.mod", "module example.invalid/parity\n\ngo 1.24\n");
    write_file(&go, "essconform/parity_test.go", PARITY_GO);
    write_file(&go, "essconform/parity-cases.json", &cases);
    run_tool(
        Command::new("go")
            .args([
                "test",
                "./essconform",
                "-run",
                "^TestLostCreationParity$",
                "-count=1",
            ])
            .env("GOWORK", "off")
            .current_dir(&go),
    );
    let package = ts.join("essconform");
    write_file(&package, "parity-cases.json", &cases);
    write_file(&package, "parity.mjs", PARITY_TS);
    write_file(
        &package,
        "parity.tsconfig.json",
        r#"{"extends":"./tsconfig.json","compilerOptions":{"types":[],"noCheck":true}}"#,
    );
    run_tool(
        Command::new("tsc")
            .args(["--project", "parity.tsconfig.json"])
            .current_dir(&package),
    );
    run_tool(Command::new("node").arg("parity.mjs").current_dir(&package));
    let read = |path: PathBuf| -> Value {
        serde_json::from_slice(
            &std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
        )
        .expect("JSON")
    };
    let from_go = read(go.join("essconform/parity-go.json"));
    let from_ts = read(package.join("parity-ts.json"));
    for (name, (answered, from_recorder)) in recorded {
        let go_rows = rows_of_written(&from_go[name]);
        let ts_rows = rows_of_written(&from_ts[name]);
        assert_eq!(go_rows, ts_rows, "{name}: Go and TypeScript");
        assert_eq!(
            go_rows, from_recorder,
            "{name}: the explorers and the recorder"
        );
        assert_eq!(
            go_rows,
            answered[1..].to_vec(),
            "{name}: the first row in answer order is the one left out"
        );
        assert_eq!(
            go_rows.len() + 1,
            answered.len(),
            "{name}: one row per lost creation is left out"
        );
    }
}
