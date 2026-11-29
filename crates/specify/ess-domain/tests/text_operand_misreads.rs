//! Two operands validation took as text where the author wrote something else, each refused as
//! `type_mismatch` rather than read silently as the text it spells.
//!
//! - A text operator (`starts_with`, `ends_with`, `contains`, `equals_ignore_case`,
//!   `in_ignore_case`) whose operand is the binder of an enclosing quantifier compared with the
//!   text of the binder's name: `{path: {starts_with: p}}` under `as: p` held for a path starting
//!   with the letter `p`. A text operator compares with a literal only, so the binder is refused,
//!   as a quoted binder under `==` is.
//! - A Timestamp compared by `==` or `!=` with text that is no RFC 3339 instant and no reading of
//!   the current time, such as `now + <a field>` (an offset has a fixed magnitude only): the text
//!   was kept and synthesis sent it as the Timestamp. Only an ordering refused it.
use ess_domain::{spec::RawSpecFile, system::Source, Specification};

fn specification(text: &str) -> Result<Specification, String> {
    let raw = RawSpecFile::parse(text).map_err(|error| error.to_string())?;
    Specification::assemble([(Source::new("subject.yaml"), raw)]).map_err(|errors| {
        errors
            .as_slice()
            .iter()
            .map(|e| format!("{:?} {} {}", e.code, e.location, e.message))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn refused(text: &str, needle: &str) -> String {
    let errors = specification(text)
        .err()
        .unwrap_or_else(|| panic!("validates, expected a refusal naming {needle:?}:\n{text}"));
    assert!(
        errors.contains("TypeMismatch") && errors.contains(needle),
        "expected a type_mismatch naming {needle:?}, got:\n{errors}"
    );
    errors
}

/// A store of prefixes and a check of one path against them, the guard written `GUARD`.
const PREFIXES: &str = r#"
format: ess/37
system: demo
version: v1
domain: demo.paths
types:
  - {name: demo.paths.StoreId, kind: newtype, of: Uuid}
entities:
  - name: demo.paths.Store
    identity: {name: store_id, type: demo.paths.StoreId}
    fields:
      - {name: prefixes, type: List<String>}
      - {name: label, type: String}
    lifecycle: {initial: Open, states: [Open], terminal: [Open]}
actors:
  - name: demo.paths.Caller
    may: [demo.paths.Define, demo.paths.Check]
events:
  - name: demo.paths.Defined
    fields:
      - {name: store_id, type: demo.paths.StoreId}
errors:
  - name: demo.paths.Unknown
  - name: demo.paths.Denied
commands:
  - name: demo.paths.Define
    input:
      - {name: prefixes, type: List<String>, example: ["/a/"]}
      - {name: label, type: String}
    outcomes:
      - name: defined
        creates: demo.paths.Store
        instance: store_id
        sets: {prefixes: input.prefixes, label: input.label}
        emits: [demo.paths.Defined]
        payload:
          demo.paths.Defined: {store_id: {generated: true}}
  - name: demo.paths.Check
    input:
      - {name: store_id, type: demo.paths.StoreId}
      - {name: path, type: String}
    outcomes:
      - name: unknown
        unknown_instance: true
        error: demo.paths.Unknown
      - name: denied
        when_subject:
          predicate:
            GUARD
        error: demo.paths.Denied
      - name: allowed
        preserves: demo.paths.Store
        instance: store_id
"#;

fn prefixes(guard: &str) -> String {
    PREFIXES.replace("GUARD", guard)
}

/// Control: a literal operand and a binder compared by `==` both validate, so the shape is
/// admitted and only the binder under a text operator is refused below.
#[test]
fn a_text_operator_over_a_literal_inside_a_quantifier_validates() {
    for guard in [
        "{not: {exists: {in: prefixes, as: p, that: {input.path: {starts_with: \"/a/\"}}}}}",
        "{not: {exists: {in: prefixes, as: p, that: \"input.path == p\"}}}",
    ] {
        specification(&prefixes(guard))
            .unwrap_or_else(|errors| panic!("the control `{guard}` validates:\n{errors}"));
    }
}

#[test]
fn a_binder_as_the_operand_of_a_text_operator_is_refused_not_read_as_its_name() {
    for operator in ["starts_with", "ends_with", "contains", "equals_ignore_case"] {
        let guard = format!(
            "{{not: {{exists: {{in: prefixes, as: p, that: {{input.path: {{{operator}: p}}}}}}}}}}"
        );
        let errors = refused(&prefixes(&guard), "not the binder `p`");
        assert!(
            errors.contains(operator),
            "the refusal names the operator `{operator}`:\n{errors}"
        );
    }
    let listed =
        "{not: {exists: {in: prefixes, as: p, that: {input.path: {in_ignore_case: [p]}}}}}";
    refused(&prefixes(listed), "not the binder `p`");
    let trimmed =
        "{not: {exists: {in: prefixes, as: p, that: {input.path: {trimmed: {starts_with: p}}}}}}";
    refused(&prefixes(trimmed), "not the binder `p`");
}

/// A grant of a claim whose hold must end a stored number of seconds from now, refused by an
/// outcome guarded by `guard`: an input guard is declared before the lookup of the claim, a guard
/// on the claim after it.
const HOLDS: &str = r"
format: ess/37
system: demo
version: v1
domain: demo.holds
types:
  - {name: demo.holds.ClaimId, kind: newtype, of: Uuid}
entities:
  - name: demo.holds.Claim
    identity: {name: claim_id, type: demo.holds.ClaimId}
    fields:
      - {name: limit_seconds, type: Integer}
      - {name: held_until, type: Optional<Timestamp>}
    lifecycle:
      initial: Queued
      states: [Queued, Held]
      terminal: [Held]
      transitions:
        - {name: grant, from: [Queued], to: Held}
actors:
  - name: demo.holds.Pool
    may: [demo.holds.Queue, demo.holds.Grant]
events:
  - name: demo.holds.Queued
    fields:
      - {name: claim_id, type: demo.holds.ClaimId}
  - name: demo.holds.Granted
    fields:
      - {name: claim_id, type: demo.holds.ClaimId}
errors:
  - name: demo.holds.Unknown
  - name: demo.holds.WrongHold
commands:
  - name: demo.holds.Queue
    input:
      - {name: limit_seconds, type: Integer}
    outcomes:
      - name: queued
        creates: demo.holds.Claim
        instance: claim_id
        sets: {limit_seconds: input.limit_seconds}
        emits: [demo.holds.Queued]
        payload:
          demo.holds.Queued: {claim_id: {generated: true}}
  - name: demo.holds.Grant
    input:
      - {name: claim_id, type: demo.holds.ClaimId}
      - {name: held_until, type: Timestamp}
    outcomes:
      INPUT_GUARD
      - name: unknown
        unknown_instance: true
        error: demo.holds.Unknown
      SUBJECT_GUARD
      - name: granted
        moves: demo.holds.Claim.grant
        instance: claim_id
        sets: {held_until: input.held_until}
        emits: [demo.holds.Granted]
        payload:
          demo.holds.Granted: {claim_id: input.claim_id}
";

fn holds(guard: &str) -> String {
    let outcome =
        format!("- name: wrong-hold\n        {guard}\n        error: demo.holds.WrongHold");
    let (input, subject) = if guard.starts_with("when:") {
        (outcome.as_str(), "")
    } else {
        ("", outcome.as_str())
    };
    HOLDS
        .replace("INPUT_GUARD", input)
        .replace("SUBJECT_GUARD", subject)
}

/// Control: an ordering against a fixed offset of now and an equality with a fixed instant
/// validate.
#[test]
fn a_timestamp_against_an_instant_or_a_fixed_offset_of_now_validates() {
    for guard in [
        "when_subject: {predicate: \"input.held_until > now + 60s\"}",
        "when_subject: {predicate: \"input.held_until != '2020-01-01T00:00:00Z'\"}",
        "when: \"held_until > now + 60s\"",
    ] {
        specification(&holds(guard))
            .unwrap_or_else(|errors| panic!("the control `{guard}` validates:\n{errors}"));
    }
}

#[test]
fn a_timestamp_equated_with_text_that_is_no_instant_is_refused_under_every_operator() {
    for guard in [
        "when_subject: {predicate: \"input.held_until != now + limit_seconds\"}",
        "when_subject: {predicate: \"input.held_until == now + limit_seconds\"}",
        "when_subject: {predicate: \"input.held_until != banana\"}",
        "when: \"held_until != banana\"",
        "when: \"held_until == 'tomorrow'\"",
    ] {
        refused(&holds(guard), "not an RFC 3339 instant");
    }
}

/// A command refusing a list of stamps by a guard written `GUARD`, over the list `stamps` and the
/// single `at`, both Timestamps.
const STAMPS: &str = r"
format: FORMAT
system: pool
version: v1
domain: pool.files
entities:
  - name: pool.files.Bundle
    identity: {name: bundle_id, type: Uuid}
    fields:
      - {name: stamps, type: List<Timestamp>}
    lifecycle: {initial: Open, states: [Open], terminal: [Open]}
errors:
  - {name: pool.files.Refused}
events:
  - name: pool.files.Opened
    fields:
      - {name: bundle_id, type: Uuid}
commands:
  - name: pool.files.Open
    input:
      - {name: stamps, type: List<Timestamp>}
      - {name: at, type: Timestamp}
    outcomes:
      - name: refused
        when: GUARD
        error: pool.files.Refused
      - name: opened
        creates: pool.files.Bundle
        instance: bundle_id
        emits: [pool.files.Opened]
        payload:
          pool.files.Opened: {bundle_id: {generated: true}}
        sets: {stamps: input.stamps}
";

fn stamps(format: &str, guard: &str) -> String {
    STAMPS.replace("FORMAT", format).replace("GUARD", guard)
}

/// A Timestamp compared with a binder in scope reads the binder, a Timestamp too, under `==`, `!=`
/// and an ordering: the binder's name is never held to the RFC 3339 form of a text literal. Two
/// nested binders compare in every format that has quantifiers; a field on the left or the right
/// of a binder is a bare word from `ess/22`.
#[test]
fn a_timestamp_compared_with_a_binder_in_scope_validates() {
    for op in ["==", "!=", "<"] {
        let nested = format!(
            "{{exists: {{in: stamps, as: x, that: {{exists: {{in: stamps, as: y, that: x {op} y}}}}}}}}"
        );
        for format in ["ess/21", "ess/22", "ess/37"] {
            specification(&stamps(format, &nested))
                .unwrap_or_else(|errors| panic!("{format} `{nested}` validates:\n{errors}"));
        }
        for guard in [
            format!("{{exists: {{in: stamps, as: stamp, that: at {op} stamp}}}}"),
            format!("{{exists: {{in: stamps, as: stamp, that: stamp {op} at}}}}"),
        ] {
            for format in ["ess/22", "ess/37"] {
                specification(&stamps(format, &guard))
                    .unwrap_or_else(|errors| panic!("{format} `{guard}` validates:\n{errors}"));
            }
        }
    }
}

/// A bare word that names no binder in scope and no field is the text it spells, and a Timestamp
/// compared with it is refused under every operator: the binder of the quantifier is `stamp`, so
/// `y` is the text "y" (the control model `expression_distinct` wrote before 0.99.21).
#[test]
fn a_timestamp_compared_with_a_bare_word_naming_no_binder_is_refused() {
    for op in ["==", "!=", "<"] {
        let guard = format!("{{exists: {{in: stamps, as: stamp, that: stamp {op} y}}}}");
        for format in ["ess/22", "ess/37"] {
            refused(&stamps(format, &guard), "not an RFC 3339 instant");
        }
    }
}
