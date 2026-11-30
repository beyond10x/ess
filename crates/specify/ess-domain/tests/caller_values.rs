//! The authenticated caller as a value source and a guard operand (source format `ess/16`,
//! beyond10x/ess#168, `docs/design/caller-values.md`).
//!
//! An actor declares `attributes:` that come with the caller's credential; `{caller: <attribute>}`
//! reads one in `payload:` and `sets:`, and `caller.<attribute>` compares one with an input field in
//! `when:` or with a stored field in `when_subject:`, and from `ess/39` in every guard that reads
//! rows.

fn spec(body: &str) -> Result<ess_domain::Specification, String> {
    let raw = ess_domain::spec::RawSpecFile::parse(body).map_err(|e| e.to_string())?;
    ess_domain::Specification::assemble([(ess_domain::system::Source::new("notes.yaml"), raw)])
        .map_err(|e| e.to_string())
}

fn accepted(body: &str) -> ess_domain::Specification {
    spec(body).unwrap_or_else(|errors| panic!("must compile:\n{errors}\n{body}"))
}

fn refused(body: &str, expected: &[&str]) {
    let error = spec(body)
        .err()
        .unwrap_or_else(|| panic!("must not compile:\n{body}"));
    for needle in expected {
        assert!(error.contains(needle), "expected {needle:?} in:\n{error}");
    }
}

/// The #168 repro, grown by the command that refuses a caller who is not the note's agent.
///
/// `{format}` is the header, `{actors}` the `actors:` block, `{created}` the `sets:` of `created`,
/// `{payload}` the `account_id` source of `NoteCreated`, `{guard}` the refusal's condition and
/// `{edit_input}` extra inputs of `EditNote`.
struct Notes<'a> {
    format: &'a str,
    actors: &'a str,
    created: &'a str,
    payload: &'a str,
    guard: &'a str,
    edit_input: &'a str,
}

const ACTORS: &str = "  - name: demo.notes.AccountUser
    attributes:
      - {name: account_id, type: demo.notes.AccountId}
      - {name: agent_id, type: demo.notes.AgentId}
    may: [demo.notes.CreateNote, demo.notes.EditNote]
";

impl Default for Notes<'_> {
    fn default() -> Self {
        Self {
            format: "ess/16",
            actors: ACTORS,
            created:
                "{account_id: {caller: account_id}, agent_id: {caller: agent_id}, text: input.text}",
            payload: "{caller: account_id}",
            guard: "when_subject: {predicate: agent_id != caller.agent_id}",
            edit_input: "",
        }
    }
}

impl Notes<'_> {
    fn render(&self) -> String {
        let Notes {
            format,
            actors,
            created,
            payload,
            guard,
            edit_input,
        } = self;
        format!(
            "format: {format}
system: demo
version: v1
summary: Minimal repro.
domains: [demo.notes]
domain: demo.notes
types:
  - {{name: demo.notes.NoteId, kind: newtype, of: Uuid}}
  - {{name: demo.notes.AccountId, kind: newtype, of: Uuid}}
  - {{name: demo.notes.AgentId, kind: newtype, of: Uuid}}
entities:
  - name: demo.notes.Note
    identity: {{name: note_id, type: demo.notes.NoteId}}
    fields:
      - {{name: account_id, type: demo.notes.AccountId}}
      - {{name: agent_id, type: demo.notes.AgentId}}
      - {{name: text, type: String}}
    lifecycle: {{initial: Open, states: [Open], terminal: [Open], transitions: []}}
actors:
{actors}
commands:
  - name: demo.notes.CreateNote
    input:
      - {{name: text, type: String}}
    outcomes:
      - name: created
        creates: demo.notes.Note
        instance: note_id
        sets: {created}
        emits: [demo.notes.NoteCreated]
        payload:
          demo.notes.NoteCreated: {{note_id: {{generated: true}}, account_id: {payload}, text: input.text}}
  - name: demo.notes.EditNote
    input:
      - {{name: note_id, type: demo.notes.NoteId}}
      - {{name: text, type: String}}
{edit_input}
    outcomes:
      - name: forbidden
        {guard}
        error: demo.notes.NotYourNote
      - name: edited
        updates: demo.notes.Note
        instance: note_id
        sets: {{text: input.text}}
        emits: [demo.notes.NoteEdited]
        payload:
          demo.notes.NoteEdited: {{note_id: input.note_id, text: input.text}}
errors:
  - name: demo.notes.NotYourNote
    summary: The caller is not the note's agent.
events:
  - name: demo.notes.NoteCreated
    fields:
      - {{name: note_id, type: demo.notes.NoteId}}
      - {{name: account_id, type: demo.notes.AccountId}}
      - {{name: text, type: String}}
  - name: demo.notes.NoteEdited
    fields:
      - {{name: note_id, type: demo.notes.NoteId}}
      - {{name: text, type: String}}
views:
  - name: demo.notes.NoteDetails
    source: demo.notes.Note
    consistency: read_your_writes
    fields:
      - {{name: note_id, type: demo.notes.NoteId}}
      - {{name: account_id, type: demo.notes.AccountId}}
      - {{name: agent_id, type: demo.notes.AgentId}}
      - {{name: text, type: String}}
"
        )
    }
}

#[test]
fn the_repro_validates_at_ess_16() {
    let spec = accepted(&Notes::default().render());
    let actor = spec
        .actors()
        .values()
        .next()
        .expect("the repro declares one actor");
    let names: Vec<&str> = actor
        .attributes
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    assert_eq!(names, ["account_id", "agent_id"]);
    let created = &spec.commands().values().next().unwrap().outcomes[0];
    assert_eq!(
        created.sets.get("account_id"),
        Some(&ess_domain::command::PayloadSource::CallerAttribute {
            attribute: "account_id".to_owned()
        }),
        "`{{caller: account_id}}` is a source, not a nested mapping"
    );
}

#[test]
fn attributes_below_ess_16_are_refused_by_format() {
    refused(
        &Notes {
            format: "ess/15",
            created: "{account_id: input.text, agent_id: input.text, text: input.text}",
            payload: "input.text",
            guard: "when: text == \"\"",
            ..Notes::default()
        }
        .render(),
        &["unsupported_format_version", "attributes", "ess/16"],
    );
}

#[test]
fn a_caller_source_below_ess_16_stays_the_nested_mapping_it_was() {
    // No `attributes:` and the old format: `{caller: account_id}` over a newtype is a nested
    // mapping, refused as the issue quotes it — not read as a caller.
    refused(
        &Notes {
            format: "ess/15",
            actors: "  - {name: demo.notes.AccountUser, may: [demo.notes.CreateNote, demo.notes.EditNote]}\n",
            created: "{account_id: {caller: account_id}, agent_id: {generated: true}, text: input.text}",
            payload: "{generated: true}",
            guard: "when: text == \"\"",
            ..Notes::default()
        }
        .render(),
        &["type_mismatch", "a nested mapping fills a struct's fields"],
    );
}

#[test]
fn a_caller_guard_below_ess_16_is_refused_by_format() {
    refused(
        &Notes {
            format: "ess/15",
            actors: "  - {name: demo.notes.AccountUser, may: [demo.notes.CreateNote, demo.notes.EditNote]}\n",
            created: "{account_id: {generated: true}, agent_id: {generated: true}, text: input.text}",
            payload: "{generated: true}",
            ..Notes::default()
        }
        .render(),
        &["unsupported_format_version", "caller.", "ess/16"],
    );
}

#[test]
fn an_attribute_no_actor_declares_is_refused() {
    refused(
        &Notes {
            payload: "{caller: tenant_id}",
            ..Notes::default()
        }
        .render(),
        &[
            "undeclared_reference",
            "tenant_id",
            "demo.notes.AccountUser",
        ],
    );
}

#[test]
fn a_caller_attribute_of_another_type_is_refused() {
    refused(
        &Notes {
            created:
                "{account_id: {caller: agent_id}, agent_id: {caller: agent_id}, text: input.text}",
            ..Notes::default()
        }
        .render(),
        &["type_mismatch", "agent_id"],
    );
}

#[test]
fn mixing_actors_with_and_without_the_attribute_is_refused_where_it_is_read() {
    let actors = format!("{ACTORS}  - {{name: demo.notes.Robot, may: [demo.notes.CreateNote]}}\n");
    refused(
        &Notes {
            actors: &actors,
            ..Notes::default()
        }
        .render(),
        &[
            "conflicting_declaration",
            "demo.notes.Robot",
            "account_id",
            "CreateNote",
        ],
    );
}

#[test]
fn a_command_no_actor_may_invoke_has_no_caller_to_read() {
    refused(
        &Notes {
            actors: "  - name: demo.notes.AccountUser\n    attributes:\n      - {name: account_id, type: demo.notes.AccountId}\n      - {name: agent_id, type: demo.notes.AgentId}\n    may: [demo.notes.EditNote]\n",
            ..Notes::default()
        }
        .render(),
        &["undeclared_reference", "no actor may invoke", "CreateNote"],
    );
}

#[test]
fn a_when_guard_compares_the_caller_with_an_input_field() {
    accepted(
        &Notes {
            guard: "when: input_account != caller.account_id",
            edit_input: "      - {name: input_account, type: demo.notes.AccountId}\n",
            ..Notes::default()
        }
        .render(),
    );
}

#[test]
fn a_when_guard_comparing_the_caller_with_another_type_is_refused() {
    refused(
        &Notes {
            guard: "when: text == caller.account_id",
            ..Notes::default()
        }
        .render(),
        &["type_mismatch"],
    );
}

#[test]
fn a_caller_operand_is_compared_with_a_field_and_nothing_else() {
    refused(
        &Notes {
            guard: "when: caller.account_id == \"x\"",
            ..Notes::default()
        }
        .render(),
        &["caller.account_id", "compared"],
    );
}

#[test]
fn a_guard_reading_an_undeclared_attribute_is_refused() {
    refused(
        &Notes {
            guard: "when_subject: {predicate: agent_id != caller.owner_id}",
            ..Notes::default()
        }
        .render(),
        &["owner_id"],
    );
}

#[test]
fn an_input_named_caller_keeps_being_read_as_the_input() {
    // `caller.<member>` under a struct input named `caller` is the input's member, as it was.
    let body = Notes {
        guard: "when: caller.flag == \"on\"",
        edit_input: "      - {name: caller, type: demo.notes.Flags}\n",
        ..Notes::default()
    }
    .render()
    .replace(
        "  - {name: demo.notes.AgentId, kind: newtype, of: Uuid}\n",
        "  - {name: demo.notes.AgentId, kind: newtype, of: Uuid}\n  - {name: demo.notes.Flags, kind: struct, fields: [{name: flag, type: String}]}\n",
    );
    accepted(&body);
}

// The caller in every guard that reads rows (source format `ess/39`, beyond10x/ess#636): a
// `when_related` predicate, each element of `all:`, a row set's `where:` and `forall:`, and the
// `where:` of a set effect read `caller.<attribute>` as `when_subject:` does.

/// The repro of beyond10x/ess#636: binding a grant to a parent is refused where the parent belongs
/// to another caller's account. `{format}` is the header, `{actors}` the `actors:` block,
/// `{bind_input}` extra inputs of `Bind`, `{bind}` its guarded branches and `{rename}` the `where:`
/// of `Rename`'s set effect.
struct Grants<'a> {
    format: &'a str,
    actors: &'a str,
    bind_input: &'a str,
    bind: &'a str,
    rename: &'a str,
}

const GRANT_ACTORS: &str = "  - name: example.g.User
    attributes:
      - {name: account_id, type: String}
    may: [example.g.Open, example.g.Bind, example.g.Rename]
";

const ELSEWHERE: &str = "      - name: missing
        when_related: {via: input.parent_id, exists: false}
        error: example.g.ParentNotFound
      - name: elsewhere
        when_related: {via: input.parent_id, predicate: account_id != caller.account_id}
        error: example.g.ParentNotFound
";

impl Default for Grants<'_> {
    fn default() -> Self {
        Self {
            format: "ess/39",
            actors: GRANT_ACTORS,
            bind_input: "",
            bind: ELSEWHERE,
            rename: "label == input.label",
        }
    }
}

impl Grants<'_> {
    fn render(&self) -> String {
        let Grants {
            format,
            actors,
            bind_input,
            bind,
            rename,
        } = self;
        format!(
            "format: {format}
system: example
version: v1
summary: Caller reads in row-reading guards.
domain: example.g
types:
  - {{name: example.g.ParentId, kind: newtype, of: Uuid}}
  - {{name: example.g.GrantId, kind: newtype, of: Uuid}}
entities:
  - name: example.g.Parent
    identity: {{name: parent_id, type: example.g.ParentId}}
    fields:
      - {{name: account_id, type: String}}
      - {{name: label, type: String}}
    lifecycle: {{initial: Open, states: [Open], terminal: [Open], transitions: []}}
  - name: example.g.Grant
    identity: {{name: grant_id, type: example.g.GrantId}}
    fields:
      - {{name: parent_id, type: example.g.ParentId}}
    lifecycle: {{initial: Held, states: [Held], terminal: [Held], transitions: []}}
actors:
{actors}
commands:
  - name: example.g.Open
    input: [{{name: label, type: String}}]
    outcomes:
      - name: opened
        creates: example.g.Parent
        instance: parent_id
        sets: {{account_id: {{caller: account_id}}, label: input.label}}
        emits: [example.g.Opened]
        payload:
          example.g.Opened: {{parent_id: {{generated: true}}}}
  - name: example.g.Bind
    input:
      - {{name: parent_id, type: example.g.ParentId}}
{bind_input}
    outcomes:
{bind}
      - name: bound
        creates: example.g.Grant
        instance: grant_id
        sets: {{parent_id: input.parent_id}}
        emits: [example.g.Bound]
        payload:
          example.g.Bound: {{grant_id: {{generated: true}}, parent_id: input.parent_id}}
  - name: example.g.Rename
    input: [{{name: label, type: String}}]
    outcomes:
      - name: renamed
        updates: example.g.Parent
        instances: {{where: {rename}}}
        sets: {{label: input.label}}
        emits: [example.g.Renamed]
        payload:
          example.g.Renamed: {{label: input.label}}
errors:
  - name: example.g.ParentNotFound
    summary: No parent of the caller's account carries the identity.
events:
  - name: example.g.Opened
    fields:
      - {{name: parent_id, type: example.g.ParentId}}
  - name: example.g.Bound
    fields:
      - {{name: grant_id, type: example.g.GrantId}}
      - {{name: parent_id, type: example.g.ParentId}}
  - name: example.g.Renamed
    fields:
      - {{name: label, type: String}}
"
        )
    }
}

/// The row-set form of `elsewhere`: no parent of that identity in the caller's account.
const ROW_SET_WHERE: &str = "      - name: elsewhere
        when_related: {entity: example.g.Parent, where: {all: [parent_id == input.parent_id, account_id == caller.account_id]}, exists: false}
        error: example.g.ParentNotFound
";

/// The `forall:` form: every parent of that identity is another account's.
const ROW_SET_FORALL: &str = "      - name: elsewhere
        when_related: {entity: example.g.Parent, where: parent_id == input.parent_id, forall: account_id != caller.account_id}
        error: example.g.ParentNotFound
";

/// The `all:` form, over two parents: the first another account's, the second the caller's.
const ALL_ELEMENTS: &str = "      - name: missing
        when_related: {via: input.parent_id, exists: false}
        error: example.g.ParentNotFound
      - name: missing-other
        when_related: {via: input.other_id, exists: false}
        error: example.g.ParentNotFound
      - name: elsewhere
        when_related: {all: [{via: input.parent_id, predicate: account_id != caller.account_id}, {via: input.other_id, predicate: account_id == caller.account_id}]}
        error: example.g.ParentNotFound
";

const OTHER_INPUT: &str = "      - {name: other_id, type: example.g.ParentId}\n";

/// `Bind` reading no caller, beside the set effect's form.
const MISSING_ONLY: &str = "      - name: missing
        when_related: {via: input.parent_id, exists: false}
        error: example.g.ParentNotFound
";

/// The set effect's form: only the caller's own parents are renamed.
const OWN_PARENTS: &str = "account_id == caller.account_id";

/// Each position, written to read the caller, with the location its refusals carry.
fn positions() -> Vec<(&'static str, Grants<'static>, &'static str)> {
    vec![
        (
            "when_related predicate",
            Grants::default(),
            "example.g.Bind.outcomes.elsewhere",
        ),
        (
            "row-set where",
            Grants {
                bind: ROW_SET_WHERE,
                ..Grants::default()
            },
            "example.g.Bind.outcomes.elsewhere",
        ),
        (
            "row-set forall",
            Grants {
                bind: ROW_SET_FORALL,
                ..Grants::default()
            },
            "example.g.Bind.outcomes.elsewhere",
        ),
        (
            "all: element",
            Grants {
                bind_input: OTHER_INPUT,
                bind: ALL_ELEMENTS,
                ..Grants::default()
            },
            "example.g.Bind.outcomes.elsewhere",
        ),
        (
            "set-effect where",
            Grants {
                bind: MISSING_ONLY,
                rename: OWN_PARENTS,
                ..Grants::default()
            },
            "example.g.Rename.outcomes.renamed",
        ),
    ]
}

/// The refusal lines at `location`.
fn refusals_at(body: &str, location: &str) -> Vec<String> {
    let error = spec(body)
        .err()
        .unwrap_or_else(|| panic!("must not compile:\n{body}"));
    let lines: Vec<String> = error
        .lines()
        .filter(|line| line.contains(location))
        .map(str::to_owned)
        .collect();
    assert!(!lines.is_empty(), "no refusal at {location}:\n{error}");
    lines
}

#[test]
fn the_636_repro_validates_at_ess_39_and_elsewhere_is_decided_by_the_caller() {
    let spec = accepted(&Grants::default().render());
    let name: ess_domain::QualifiedName = "example.g.Bind".parse().unwrap();
    let command = &spec.commands()[&name];
    let decided: Vec<(&str, bool)> = command
        .outcomes
        .iter()
        .map(|outcome| {
            (
                outcome.name.as_str(),
                ess_domain::command::caller_value::decides(&spec, command, outcome),
            )
        })
        .collect();
    assert_eq!(
        decided,
        [("missing", false), ("elsewhere", true), ("bound", false)]
    );
}

#[test]
fn every_row_reading_position_reads_the_caller_at_ess_39() {
    for (position, grants, _) in positions() {
        let body = grants.render();
        spec(&body).unwrap_or_else(|errors| panic!("{position} must compile:\n{errors}\n{body}"));
    }
}

#[test]
fn a_row_set_guard_reading_the_caller_is_decided_by_the_caller() {
    for bind in [ROW_SET_WHERE, ROW_SET_FORALL] {
        let spec = accepted(
            &Grants {
                bind,
                ..Grants::default()
            }
            .render(),
        );
        let name: ess_domain::QualifiedName = "example.g.Bind".parse().unwrap();
        let command = &spec.commands()[&name];
        let elsewhere = &command.outcomes[0];
        assert_eq!(elsewhere.name.as_str(), "elsewhere");
        assert!(ess_domain::command::caller_value::decides(
            &spec, command, elsewhere
        ));
    }
}

#[test]
fn every_row_reading_position_below_ess_39_is_refused_naming_ess_39() {
    for format in ["ess/36", "ess/38"] {
        for (position, grants, location) in positions() {
            let body = Grants { format, ..grants }.render();
            let lines = refusals_at(&body, location);
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains("unsupported_format_version")
                        && line.contains("ess/39")),
                "{position} at {format}: {lines:#?}"
            );
            assert!(
                !lines
                    .iter()
                    .any(|line| line.contains("not a declared observable root")),
                "{position} at {format} still reads as ESS-COMMAND-003: {lines:#?}"
            );
        }
    }
}

#[test]
fn an_actor_lacking_the_attribute_is_refused_in_every_row_reading_position() {
    let actors = format!(
        "{GRANT_ACTORS}  - {{name: example.g.Robot, may: [example.g.Bind, example.g.Rename]}}\n"
    );
    for (position, grants, location) in positions() {
        let body = Grants {
            actors: &actors,
            ..grants
        }
        .render();
        let lines = refusals_at(&body, location);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("conflicting_declaration")
                    && line.contains("account_id")
                    && line
                        .split_once("(hint:")
                        .is_some_and(|(_, hint)| hint.contains("example.g.Robot"))),
            "{position}: {lines:#?}"
        );
    }
}

#[test]
fn an_attribute_no_actor_declares_is_refused_in_every_row_reading_position() {
    for (position, grants, location) in positions() {
        let bind = grants.bind.replace("caller.account_id", "caller.tenant_id");
        let rename = grants
            .rename
            .replace("caller.account_id", "caller.tenant_id");
        let body = Grants {
            bind: &bind,
            rename: &rename,
            ..grants
        }
        .render();
        let lines = refusals_at(&body, location);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("undeclared_reference") && line.contains("tenant_id")),
            "{position}: {lines:#?}"
        );
    }
}

#[test]
fn an_ordering_or_a_literal_against_the_caller_stays_unobservable_in_a_row_reading_guard() {
    for (position, grants, location) in positions() {
        for (from, to) in [
            (
                "account_id != caller.account_id",
                "account_id < caller.account_id",
            ),
            (
                "account_id == caller.account_id",
                "account_id < caller.account_id",
            ),
            (
                "account_id != caller.account_id",
                "caller.account_id == \"x\"",
            ),
            (
                "account_id == caller.account_id",
                "caller.account_id == \"x\"",
            ),
        ] {
            let bind = grants.bind.replace(from, to);
            let rename = grants.rename.replace(from, to);
            if bind == grants.bind && rename == grants.rename {
                continue;
            }
            let body = Grants {
                bind: &bind,
                rename: &rename,
                bind_input: grants.bind_input,
                ..Grants::default()
            }
            .render();
            let lines = refusals_at(&body, location);
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains("unobservable_fact") && line.contains("caller")),
                "{position} with `{to}`: {lines:#?}"
            );
        }
    }
}

#[test]
fn a_caller_compared_with_a_field_of_another_type_is_refused_in_a_row_reading_guard() {
    let actors = GRANT_ACTORS.replace(
        "{name: account_id, type: String}",
        "{name: account_id, type: example.g.ParentId}",
    );
    let body = Grants {
        actors: &actors,
        ..Grants::default()
    }
    .render();
    let lines = refusals_at(&body, "example.g.Bind.outcomes.elsewhere");
    assert!(
        lines.iter().any(|line| line.contains("type_mismatch")),
        "{lines:#?}"
    );
}

// ---- a view selects rows by a caller attribute (ess/39) -----------------------------------------

/// The story's repro: `MyNotes` answers the notes of the caller's own account,
/// `filter: account_id == caller.account_id`, and `User`, who declares `account_id`, may read it.
const VIEW_ROWS: &str =
    include_str!("../../../verify/ess-conformance/tests/fixtures/caller-view-rows.yaml");

/// Where a refusal of the view's filter is located.
const MY_NOTES: &str = "example.v.MyNotes";

/// [`VIEW_ROWS`] with each `(from, to)` replaced, each `from` found exactly once.
fn view_rows_with(edits: &[(&str, &str)]) -> String {
    edits.iter().fold(VIEW_ROWS.to_owned(), |text, (from, to)| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text.replacen(from, to, 1)
    })
}

#[test]
fn a_view_filter_reads_the_caller_of_the_read_at_ess_39() {
    accepted(VIEW_ROWS);
    accepted(&view_rows_with(&[(
        "filter: account_id == caller.account_id",
        "filter: {all: [account_id == caller.account_id, text != \"\"]}",
    )]));
    accepted(&view_rows_with(&[(
        "filter: account_id == caller.account_id",
        "filter: {any: [caller.account_id != account_id, text == \"shared\"]}",
    )]));
}

#[test]
fn a_view_filter_reading_the_caller_below_ess_39_is_refused_naming_ess_39() {
    let lines = refusals_at(
        &view_rows_with(&[("format: ess/39", "format: ess/38")]),
        MY_NOTES,
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("unsupported_format_version") && line.contains("ess/39")),
        "{lines:#?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("not a declared observable root")),
        "{lines:#?}"
    );
}

#[test]
fn a_reader_lacking_the_attribute_is_refused_naming_it() {
    let lines = refusals_at(
        &view_rows_with(&[(
            "    may: [example.v.Write, example.v.MyNotes]\n",
            "    may: [example.v.Write, example.v.MyNotes]\n  - {name: example.v.Robot, may: [example.v.MyNotes]}\n",
        )]),
        MY_NOTES,
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("conflicting_declaration")
                && line.contains("may read it")
                && line
                    .split_once("(hint:")
                    .is_some_and(|(_, hint)| hint.contains("example.v.Robot"))),
        "{lines:#?}"
    );
}

#[test]
fn a_view_no_actor_may_read_has_no_caller_to_read() {
    let lines = refusals_at(
        &view_rows_with(&[(
            "    may: [example.v.Write, example.v.MyNotes]\n",
            "    may: [example.v.Write]\n",
        )]),
        MY_NOTES,
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("undeclared_reference")
                && line.contains("no actor may read `example.v.MyNotes`")),
        "{lines:#?}"
    );
}

#[test]
fn an_attribute_no_reader_declares_is_refused() {
    let lines = refusals_at(
        &view_rows_with(&[("caller.account_id", "caller.tenant_id")]),
        MY_NOTES,
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains("undeclared_reference") && line.contains("tenant_id")),
        "{lines:#?}"
    );
}

#[test]
fn an_ordering_or_a_literal_against_the_caller_stays_unobservable_in_a_view_filter() {
    for filter in [
        "filter: account_id < caller.account_id",
        "filter: caller.account_id == \"x\"",
    ] {
        let lines = refusals_at(
            &view_rows_with(&[("filter: account_id == caller.account_id", filter)]),
            MY_NOTES,
        );
        assert!(
            lines.iter().any(|line| line.contains("unobservable_fact")),
            "{filter}: {lines:#?}"
        );
    }
}

#[test]
fn a_caller_compared_with_a_field_of_another_type_is_refused_in_a_view_filter() {
    let lines = refusals_at(
        &view_rows_with(&[(
            "filter: account_id == caller.account_id",
            "filter: note_id == caller.account_id",
        )]),
        MY_NOTES,
    );
    assert!(
        lines.iter().any(|line| line.contains("type_mismatch")),
        "{lines:#?}"
    );
}
