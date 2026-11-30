//! A guard reads a fact through a digest or encoding function (`ess/27`,
//! `story:digest-and-encoding-functions-in-expressions`, beyond10x/ess#584):
//! `challenge != base64url(sha256(ascii(input.verifier)))`, RFC 7636 PKCE `S256`.
//!
//! The reproduction validates below `ess/27` only with the check left to an `external:` cause; from
//! `ess/27` the transform is a held-row predicate. Each function is typed: `sha256` takes a String
//! (its UTF-8 bytes) or Bytes, `base64url` Bytes, `ascii` a String, and a misuse is refused naming
//! the type it takes. A function of a fact is a command guard's operand; elsewhere it is refused by
//! name.

const MODEL: &str =
    include_str!("../../../verify/ess-conformance/tests/fixtures/digest-guard.yaml");

const TRANSFORM: &str = "challenge != base64url(sha256(ascii(input.verifier)))";

fn spec(body: &str) -> Result<ess_domain::Specification, String> {
    let raw = ess_domain::spec::RawSpecFile::parse(body).map_err(|e| e.to_string())?;
    ess_domain::Specification::assemble([(ess_domain::system::Source::new("pkce.yaml"), raw)])
        .map_err(|e| e.to_string())
}

fn refused(body: &str) -> String {
    match spec(body) {
        Ok(_) => panic!("the document validates:\n{body}"),
        Err(errors) => errors,
    }
}

fn at(format: &str, body: &str) -> String {
    body.replacen("format: ess/27", &format!("format: {format}"), 1)
}

/// The reproduction with the check left to the implementation: the `mismatch` branch an
/// `external:` refusal, as the starting release has to write it.
fn with_external_cause(body: &str) -> String {
    body.replace(
        "      - name: mismatch
        when_subject:
          predicate:
            all:
              - method == S256
              - challenge != base64url(sha256(ascii(input.verifier)))
        error: demo.pkce.InvalidVerifier
",
        "      - name: mismatch
        external: the S256 transform of the verifier differs from the stored challenge
        error: demo.pkce.InvalidVerifier
",
    )
    // The reproduction is the S256 check alone: beside a held-state refusal declared after it, the
    // stand-in is refused for the order it would answer in (beyond10x/ess#584, attempt 2).
    .replace(
        "      - name: redirect-mismatch
        when_subject: {predicate: redirect_uri != input.redirect_uri}
        error: demo.pkce.RedirectMismatch
",
        "",
    )
}

#[test]
fn the_reproduction_validates_below_ess_27_only_with_an_external_cause() {
    spec(&with_external_cause(&at("ess/26", MODEL))).unwrap_or_else(|errors| panic!("{errors}"));
    let errors = refused(&at("ess/26", MODEL));
    assert!(
        errors.contains("unsupported_format_version") && errors.contains("ess/27"),
        "{errors}"
    );
}

#[test]
fn the_transform_validates_in_when_subject_from_ess_27() {
    spec(MODEL).unwrap_or_else(|errors| panic!("{errors}"));
    // Without `ascii`, `sha256` reads the String's UTF-8 bytes.
    spec(&MODEL.replace(TRANSFORM, "challenge != base64url(sha256(input.verifier))"))
        .unwrap_or_else(|errors| panic!("{errors}"));
}

#[test]
fn a_misused_function_is_refused_naming_the_type_it_takes() {
    for (written, says) in [
        (
            "challenge != base64url(input.verifier)",
            "`base64url` takes Bytes",
        ),
        (
            "challenge != base64url(ascii(sha256(input.verifier)))",
            "`ascii` takes a String",
        ),
        ("challenge != sha256(input.verifier)", "Bytes"),
    ] {
        let errors = refused(&MODEL.replace(TRANSFORM, written));
        assert!(
            errors.contains("type_mismatch") && errors.contains(says),
            "{written}: {errors}"
        );
    }
    let integer = MODEL.replace(
        "      - {name: verifier, type: String}",
        "      - {name: verifier, type: Integer}",
    );
    let errors = refused(&integer);
    assert!(errors.contains("`ascii` takes a String"), "{errors}");
}

#[test]
fn a_function_outside_a_command_guard_is_refused_by_name() {
    let invariant = MODEL.replace(
        "      - {name: redirect_uri, type: String}
    lifecycle:",
        "      - {name: redirect_uri, type: String}
    invariants:
      - challenge != base64url(sha256(ascii(redirect_uri)))
    lifecycle:",
    );
    let errors = refused(&invariant);
    assert!(
        errors.contains("unsupported_construct") && errors.contains("command outcome's guards"),
        "{errors}"
    );
}

#[test]
fn a_quoted_call_is_the_text_it_spells_in_every_format() {
    let quoted = MODEL.replace(
        TRANSFORM,
        "challenge != \"base64url(sha256(ascii(input.verifier)))\"",
    );
    spec(&quoted).unwrap_or_else(|errors| panic!("{errors}"));
    spec(&at("ess/26", &quoted)).unwrap_or_else(|errors| panic!("{errors}"));
}

/// The formats a call spelling is held to: below `ess/22`, where nothing on the right is resolved,
/// from it, the first that reads a function, and the newest.
const FORMATS: [&str; 4] = ["ess/21", "ess/26", "ess/27", "ess/38"];

/// The reproduction with the transform's comparison written `written`, in `when_subject:`.
fn subject(format: &str, written: &str) -> String {
    at(format, &MODEL.replace(TRANSFORM, written))
}

/// The reproduction with the `mismatch` branch guarded by `written` in `when:`, over the input.
fn input_guard(format: &str, written: &str) -> String {
    let guarded = MODEL.replace(
        "        when_subject:
          predicate:
            all:
              - method == S256
              - challenge != base64url(sha256(ascii(input.verifier)))
",
        &format!("        when: \"{written}\"\n"),
    );
    assert_ne!(guarded, MODEL, "the `when:` replacement applies");
    at(format, &guarded)
}

fn refused_as(body: &str, code: &str, says: &str) {
    let errors = refused(body);
    assert!(
        errors.contains(code) && errors.contains(says),
        "expected `{code}` saying {says:?}, got:\n{errors}"
    );
}

/// Unquoted text that is a call, or that joins facts with an operator, is never the String it
/// spells: compared with a String fact it was kept as that text, validated and compiled to it
/// (`digest != "base64url(sha256(ascii(route), ascii(input.body)))"`). Refused at every format, in
/// `when_subject:` and in `when:`; an unknown name as `undeclared_reference` naming the functions
/// there are, every other call that is no function of one fact as `type_mismatch`.
#[test]
fn an_unquoted_call_that_is_no_function_of_one_fact_is_refused_never_a_string() {
    let cases = [
        (
            "challenge != base64url(sha256(ascii(redirect_uri), ascii(input.verifier)))",
            "redirect_uri != base64url(sha256(ascii(redirect_uri), ascii(verifier)))",
            "type_mismatch",
            "`sha256` takes 1 argument",
        ),
        (
            "challenge != base64url(sha256(ascii(redirect_uri + input.verifier)))",
            "redirect_uri != base64url(sha256(ascii(redirect_uri + verifier)))",
            "type_mismatch",
            "no specification format reads an expression of several facts",
        ),
        (
            "challenge != hex(sha256(tuple(redirect_uri, input.verifier)))",
            "redirect_uri != hex(sha256(tuple(redirect_uri, verifier)))",
            "undeclared_reference",
            "`hex` is no function; the functions are `round`, `abs`, `min`, `max`, `coalesce`, \
             `sha256`, `base64url`, `ascii`, `split_part`",
        ),
        (
            "challenge != frobnicate(input.verifier)",
            "redirect_uri != frobnicate(verifier)",
            "undeclared_reference",
            "`frobnicate` is no function",
        ),
    ];
    for format in FORMATS {
        for (when_subject, when, code, says) in cases {
            refused_as(&subject(format, when_subject), code, says);
            refused_as(&input_guard(format, when), code, says);
        }
    }
}

/// Below `ess/22` nothing on the right of a comparison is resolved, so a call the format would
/// read from `ess/27` was kept as text there; it is refused naming `ess/27`, as from `ess/22`.
#[test]
fn a_function_of_one_fact_below_ess_22_is_refused_naming_ess_27() {
    refused_as(
        &subject("ess/21", TRANSFORM),
        "unsupported_format_version",
        "ess/27",
    );
    refused_as(
        &input_guard(
            "ess/21",
            "redirect_uri != base64url(sha256(ascii(verifier)))",
        ),
        "unsupported_format_version",
        "ess/27",
    );
}

/// From `ess/22`, where a word on the right names a fact, an operator between two facts is no
/// offset and no text.
#[test]
fn an_unquoted_operator_between_facts_is_refused_never_a_string() {
    for format in ["ess/22", "ess/27", "ess/38"] {
        refused_as(
            &subject(format, "challenge != redirect_uri + input.verifier"),
            "type_mismatch",
            "no specification format reads an expression of several facts",
        );
        refused_as(
            &input_guard(format, "redirect_uri != redirect_uri + verifier"),
            "type_mismatch",
            "no specification format reads an expression of several facts",
        );
    }
}

/// Controls: quoted, each operand above is the text it spells; a bare word stays the text it was;
/// a function of one fact validates where it did.
#[test]
fn quoted_text_and_bare_words_stay_the_literals_they_were() {
    for format in FORMATS {
        for written in [
            "challenge != \"base64url(sha256(ascii(redirect_uri), ascii(input.verifier)))\"",
            "challenge != 'base64url(sha256(ascii(redirect_uri + input.verifier)))'",
            "challenge != 'hex(sha256(tuple(redirect_uri, input.verifier)))'",
            "challenge != 'frobnicate(input.verifier)'",
            "challenge != 'redirect_uri + input.verifier'",
            "challenge != opaque",
            "challenge != read-only",
        ] {
            spec(&subject(format, written))
                .unwrap_or_else(|errors| panic!("{format} `{written}` validates:\n{errors}"));
        }
        for written in [
            "redirect_uri != 'frobnicate(verifier)'",
            "redirect_uri != 'redirect_uri + verifier'",
            "redirect_uri != opaque",
        ] {
            spec(&input_guard(format, written))
                .unwrap_or_else(|errors| panic!("{format} `{written}` validates:\n{errors}"));
        }
    }
    for format in ["ess/27", "ess/38"] {
        spec(&subject(format, TRANSFORM)).unwrap_or_else(|errors| panic!("{errors}"));
        spec(&input_guard(
            format,
            "redirect_uri != base64url(sha256(ascii(verifier)))",
        ))
        .unwrap_or_else(|errors| panic!("{errors}"));
    }
}
