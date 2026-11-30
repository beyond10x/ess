//! One part of a text cut at a separator, `split_part(<text>, "<separator>", <position>)`, from
//! `ess/40` (`docs/design/text-split-part.md`).
//!
//! The model is a unit whose identity carries its plan before the first colon, and a command that
//! reads the plan by identity and refuses a unit of another plan: the call on the left of a
//! `when_related:` predicate, compared with the input that names the related row, a newtype of
//! `String`. Wherever a function of a fact is admitted the call is admitted from `ess/40`, and
//! refused below it naming `ess/40`; a text of another type, a computed separator or position, and
//! a call outside a command guard are refused by name. From `ess/40` a bare word in such a
//! predicate that spells the related row's identity or an input field, which the predicate reads
//! as the text it spells, is refused naming `input.<field>`.

const MODEL: &str =
    include_str!("../../../verify/ess-conformance/tests/fixtures/text-split-part.yaml");

const GUARD: &str = "split_part(input.unit_id, \":\", 1) != input.plan_id";

fn spec(body: &str) -> Result<ess_domain::Specification, String> {
    let raw = ess_domain::spec::RawSpecFile::parse(body).map_err(|e| e.to_string())?;
    ess_domain::Specification::assemble([(ess_domain::system::Source::new("scoped.yaml"), raw)])
        .map_err(|e| e.to_string())
}

fn refused(body: &str) -> String {
    match spec(body) {
        Ok(_) => panic!("the document validates:\n{body}"),
        Err(errors) => errors,
    }
}

fn at(format: &str, body: &str) -> String {
    body.replacen("format: ess/40", &format!("format: {format}"), 1)
}

/// The model with the related guard written `written` instead.
fn guarded(written: &str) -> String {
    let body = MODEL.replace(GUARD, written);
    assert_ne!(body, MODEL, "the fixture holds `{GUARD}`");
    body
}

/// The model with no call, valid at a format before `ess/40`.
fn without_calls(guard: &str) -> String {
    MODEL
        .replace(GUARD, guard)
        .replace("split_part(tag, \".\", 1) == \"sys\"", "tag == \"sys\"")
}

#[test]
fn the_part_of_an_identity_is_compared_with_the_input_naming_the_related_row_from_ess_40() {
    spec(MODEL).unwrap_or_else(|errors| panic!("{errors}"));
    for written in [
        "{compare: {left: {expr: 'split_part(input.unit_id, \":\", 1)'}, op: ne, right: {fact: input.plan_id}}}",
        "input.plan_id != split_part(input.unit_id, \":\", 1)",
        "split_part(input.unit_id, \":\", -1) == input.step",
        "split_part(split_part(input.unit_id, \":\", -1), \".\", 1) != title",
        "coalesce(split_part(input.unit_id, \":\", 2), \"\") == title",
    ] {
        spec(&guarded(written)).unwrap_or_else(|errors| panic!("{written}: {errors}"));
    }
    // An input guard compares the part with another input by its bare name; it answers at step 1,
    // so it is declared first.
    let in_when = MODEL.replace(
        "      - {name: no-unit, unknown_instance: true, error: scoped.stage.NoUnit}
      - name: no-plan
        when_related: {via: input.plan_id, exists: false}
        error: scoped.stage.NoPlan
      - name: other-plan
        when_related:
          via: input.plan_id
          predicate: split_part(input.unit_id, \":\", 1) != input.plan_id
        error: scoped.stage.OtherPlan",
        "      - name: other-plan
        when: split_part(unit_id, \":\", 1) != plan_id
        error: scoped.stage.OtherPlan
      - {name: no-unit, unknown_instance: true, error: scoped.stage.NoUnit}
      - name: no-plan
        when_related: {via: input.plan_id, exists: false}
        error: scoped.stage.NoPlan",
    );
    assert_ne!(in_when, MODEL);
    spec(&in_when).unwrap_or_else(|errors| panic!("{errors}"));
}

#[test]
fn below_ess_40_the_call_is_refused_naming_ess_40() {
    for format in ["ess/39", "ess/30"] {
        let errors = refused(&at(format, MODEL));
        assert!(
            errors.contains("unsupported_format_version")
                && errors.contains("`split_part`")
                && errors.contains("ess/40")
                && errors.contains("format: ess/40"),
            "{format}: {errors}"
        );
    }
    spec(&at(
        "ess/39",
        &without_calls("input.unit_id != input.plan_id"),
    ))
    .unwrap_or_else(|errors| panic!("{errors}"));
}

#[test]
fn the_text_is_a_string_and_the_separator_and_position_are_literals() {
    for (written, says) in [
        (
            "split_part(input.unit_id, \"\", 1) != input.plan_id",
            "a separator of at least one character",
        ),
        (
            "split_part(input.unit_id, input.step, 1) != input.plan_id",
            "a separator of at least one character",
        ),
        (
            "split_part(input.unit_id, \":\", 0) != input.plan_id",
            "never `0`",
        ),
        (
            "split_part(input.unit_id, \":\", 1.5) != input.plan_id",
            "a whole-number literal",
        ),
    ] {
        let errors = refused(&guarded(written));
        assert!(
            errors.contains("type_mismatch") && errors.contains(says),
            "{written}: {errors}"
        );
    }
    let numeric = MODEL.replace(
        "      - {name: tag, type: String}\n    outcomes:",
        "      - {name: tag, type: String}\n      - {name: rank, type: Integer}\n    outcomes:",
    );
    let numeric = numeric.replace(
        "split_part(tag, \".\", 1) == \"sys\"",
        "split_part(rank, \".\", 1) == \"sys\"",
    );
    let errors = refused(&numeric);
    assert!(
        errors.contains("type_mismatch") && errors.contains("`split_part` takes a String"),
        "{errors}"
    );
}

#[test]
fn a_part_is_a_value_from_ess_40_and_no_operand_outside_a_command_guard() {
    let valued = MODEL
        .replace(
            "sets: {step: input.step}",
            "sets: {step: {expr: 'split_part(input.step, \"/\", -1)'}}",
        )
        .replace(
            "      - {name: title, type: String}\n  - name: scoped.stage.Units",
            "      - {name: title, type: String}\n      - {name: prefix, type: String, expr: 'split_part(title, \" \", 1)'}\n  - name: scoped.stage.Units",
        );
    assert_eq!(valued.matches("split_part(").count(), 4, "{valued}");
    spec(&valued).unwrap_or_else(|errors| panic!("{errors}"));
    for value in [
        "sets: {step: {expr: 'split_part(input.step, \"/\", -1)'}}",
        "{name: prefix, type: String, expr: 'split_part(title, \" \", 1)'}",
    ] {
        let only = without_calls("input.unit_id != input.plan_id").replace(
            if value.starts_with("sets") {
                "sets: {step: input.step}"
            } else {
                "      - {name: title, type: String}\n  - name: scoped.stage.Units"
            },
            &if value.starts_with("sets") {
                value.to_owned()
            } else {
                format!("      - {{name: title, type: String}}\n      - {value}\n  - name: scoped.stage.Units")
            },
        );
        assert_eq!(only.matches("split_part(").count(), 1, "{only}");
        let errors = refused(&at("ess/39", &only));
        assert!(
            errors.contains("unsupported_format_version") && errors.contains("ess/40"),
            "{value}: {errors}"
        );
    }
    let filtered = MODEL.replace(
        "    consistency: read_your_writes\n    fields:\n      - {name: unit_id",
        "    consistency: read_your_writes\n    filter: split_part(unit_id, \":\", 1) == \"p\"\n    fields:\n      - {name: unit_id",
    );
    assert_ne!(filtered, MODEL);
    let errors = refused(&filtered);
    assert!(
        errors.contains("unsupported_construct") && errors.contains("command outcome's guards"),
        "{errors}"
    );
}

/// The trap a qualifier guard walks into: in a `when_related:` predicate the related row's identity
/// and the input are no stored field of the row, so a bare `plan_id` read as the text `"plan_id"` and
/// the guard compared every unit's plan with that text. From `ess/40` it is refused naming
/// `input.plan_id`, as a word naming a stored field is; below it the word keeps its reading.
#[test]
fn a_bare_word_naming_the_related_identity_or_an_input_is_refused_from_ess_40() {
    for (written, names, repair) in [
        (
            "split_part(input.unit_id, \":\", 1) != plan_id",
            "the identity of the related `scoped.stage.Plan`",
            "input.plan_id",
        ),
        (
            "input.unit_id != plan_id",
            "the identity of the related `scoped.stage.Plan`",
            "input.plan_id",
        ),
        ("title == step", "the input field `step`", "input.step"),
        (
            "{not: {input.unit_id: {starts_with: plan_id}}}",
            "the identity of the related `scoped.stage.Plan`",
            "input.plan_id",
        ),
        (
            "{title: {equals_ignore_case: unit_id}}",
            "the input field `unit_id`",
            "input.unit_id",
        ),
    ] {
        let errors = refused(&guarded(written));
        assert!(
            errors.contains("type_mismatch")
                && errors.contains("as the text literal")
                && errors.contains(names)
                && errors.contains(&format!("write `{repair}`")),
            "{written}: {errors}"
        );
        let older = without_calls(written).replace(
            "split_part(input.unit_id, \":\", 1) != plan_id",
            "input.unit_id != plan_id",
        );
        spec(&at("ess/39", &older)).unwrap_or_else(|errors| panic!("{written}: {errors}"));
    }
    // A quoted word that names neither, and a stored field read bare, keep their readings.
    spec(&guarded("title != \"plan\"")).unwrap_or_else(|errors| panic!("{errors}"));
    spec(&guarded("split_part(input.unit_id, \":\", 1) != title"))
        .unwrap_or_else(|errors| panic!("{errors}"));
}
