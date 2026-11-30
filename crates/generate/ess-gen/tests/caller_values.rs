//! The published contract names the caller (source format `ess/16`, beyond10x/ess#168,
//! `docs/design/caller-values.md`): an actor's page lists what its credential carries, an operation
//! names the caller attributes it reads, and a refusal the caller decides answers `403`.
use ess_compiler::ir::EssIr;
use ess_compiler::resolve::compile;
use ess_compiler::source::SourceMap;
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;

const NOTES: &str = "format: ess/16
system: demo
version: v1
summary: Minimal repro.
domain: demo.notes
types:
  - {name: demo.notes.NoteId, kind: newtype, of: Uuid}
  - {name: demo.notes.AccountId, kind: newtype, of: Uuid}
  - {name: demo.notes.AgentId, kind: newtype, of: Uuid}
entities:
  - name: demo.notes.Note
    identity: {name: note_id, type: demo.notes.NoteId}
    fields:
      - {name: account_id, type: demo.notes.AccountId}
      - {name: agent_id, type: demo.notes.AgentId}
      - {name: text, type: String}
    lifecycle: {initial: Open, states: [Open], terminal: [Open], transitions: []}
actors:
  - name: demo.notes.AccountUser
    attributes:
      - {name: account_id, type: demo.notes.AccountId}
      - {name: agent_id, type: demo.notes.AgentId}
    may: [demo.notes.CreateNote, demo.notes.EditNote]
commands:
  - name: demo.notes.CreateNote
    input:
      - {name: text, type: String}
    outcomes:
      - name: created
        creates: demo.notes.Note
        instance: note_id
        sets: {account_id: {caller: account_id}, agent_id: {caller: agent_id}, text: input.text}
        emits: [demo.notes.NoteCreated]
        payload:
          demo.notes.NoteCreated: {note_id: {generated: true}, account_id: {caller: account_id}, text: input.text}
  - name: demo.notes.EditNote
    input:
      - {name: note_id, type: demo.notes.NoteId}
      - {name: text, type: String}
    outcomes:
      - name: forbidden
        when_subject: {predicate: agent_id != caller.agent_id}
        error: demo.notes.NotYourNote
      - name: edited
        updates: demo.notes.Note
        instance: note_id
        sets: {text: input.text}
        emits: [demo.notes.NoteEdited]
        payload:
          demo.notes.NoteEdited: {note_id: input.note_id}
errors:
  - name: demo.notes.NotYourNote
    summary: The caller is not the note's agent.
events:
  - name: demo.notes.NoteCreated
    fields:
      - {name: note_id, type: demo.notes.NoteId}
      - {name: account_id, type: demo.notes.AccountId}
      - {name: text, type: String}
  - name: demo.notes.NoteEdited
    fields:
      - {name: note_id, type: demo.notes.NoteId}
views:
  - name: demo.notes.NoteDetails
    source: demo.notes.Note
    consistency: read_your_writes
    fields:
      - {name: note_id, type: demo.notes.NoteId}
      - {name: account_id, type: demo.notes.AccountId}
components:
  - component: notes-service
    owns:
      domains: [demo.notes]
    accepts:
      commands: [demo.notes.CreateNote, demo.notes.EditNote]
    publishes:
      events: [demo.notes.NoteCreated, demo.notes.NoteEdited]
";

fn ir() -> EssIr {
    let raw = RawSpecFile::parse(NOTES).unwrap();
    let spec = Specification::assemble([(Source::new("notes.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}"));
    compile(&spec, &SourceMap::new()).unwrap()
}

fn artifact(ir: &EssIr, part: &str) -> String {
    ess_gen::generate_all(ir)
        .unwrap()
        .into_iter()
        .filter(|(path, _)| path.contains(part))
        .map(|(path, artifact)| format!("== {path}\n{}", artifact.contents))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_refusal_the_caller_decides_answers_forbidden() {
    let ir = ir();
    let edit = &ir.commands()[&"demo.notes.EditNote".parse().unwrap()];
    assert_eq!(ess_gen::http::status(&edit.outcomes[0]), "403");
    assert_eq!(
        ess_gen::http::status(&edit.outcomes[1]),
        ess_gen::http::TAKEN
    );
    let openapi = artifact(&ir, "openapi");
    assert!(openapi.contains("'403':"), "{openapi}");
}

#[test]
fn the_openapi_operation_names_the_caller_attributes_it_reads() {
    let openapi = artifact(&ir(), "openapi");
    assert!(openapi.contains("x-ess-caller:"), "{openapi}");
    assert!(openapi.contains("- account_id"), "{openapi}");
    assert!(openapi.contains("- agent_id"), "{openapi}");
}

#[test]
fn the_actor_page_lists_what_the_credential_carries() {
    let docs = artifact(&ir(), ".md");
    assert!(
        docs.contains("Its credential carries:"),
        "the actor names its attributes: {docs}"
    );
    assert!(docs.contains("`account_id`"), "{docs}");
}

const DESK: &str = "format: ess/34
system: example
version: v1
summary: Desks an owner relabels and locks.
domain: example.desk
types:
  - {name: example.desk.DeskId, kind: newtype, of: Uuid}
  - {name: example.desk.OwnerId, kind: newtype, of: Uuid}
actors:
  - name: example.desk.Author
    attributes:
      - {name: owner_id, type: example.desk.OwnerId}
    may: [example.desk.Open, example.desk.Veto, example.desk.Lock, example.desk.Stamp, example.desk.Claim, example.desk.Audit]
entities:
  - name: example.desk.Desk
    identity: {name: desk_id, type: example.desk.DeskId}
    fields:
      - {name: owner_id, type: Optional<example.desk.OwnerId>}
      - {name: label, type: String}
    lifecycle: {initial: Open, states: [Open], terminal: [Open]}
errors:
  - {name: example.desk.NoSuchDesk, fields: []}
  - {name: example.desk.Vetoed, fields: []}
  - name: example.desk.Locked
    fields:
      - {name: by, type: example.desk.OwnerId}
commands:
  - name: example.desk.Open
    input:
      - {name: desk_id, type: example.desk.DeskId}
      - {name: label, type: String}
    outcomes:
      - name: opened
        creates: example.desk.Desk
        instance: desk_id
        sets:
          label: input.label
          owner_id: {caller: owner_id}
        emits: [example.desk.Opened]
        payload:
          example.desk.Opened: {desk_id: input.desk_id}
  - name: example.desk.Veto
    input:
      - {name: desk_id, type: example.desk.DeskId}
      - {name: label, type: String}
    outcomes:
      - {name: no-such-desk, unknown_instance: true, error: example.desk.NoSuchDesk}
      - name: vetoed
        external: someone outside the model vetoes a relabel by the owner
        when_subject: {predicate: owner_id == caller.owner_id}
        error: example.desk.Vetoed
      - name: relabelled
        updates: example.desk.Desk
        instance: desk_id
        sets: {label: input.label}
        emits: [example.desk.Relabelled]
        payload:
          example.desk.Relabelled: {desk_id: input.desk_id}
  - name: example.desk.Lock
    input:
      - {name: desk_id, type: example.desk.DeskId}
    outcomes:
      - name: locked
        error: example.desk.Locked
        payload:
          example.desk.Locked: {by: {caller: owner_id}}
  - name: example.desk.Stamp
    input:
      - {name: desk_id, type: example.desk.DeskId}
    outcomes:
      - name: stamped
        emits: [example.desk.Stamped]
        payload:
          example.desk.Stamped: {by: {caller: owner_id}}
  - name: example.desk.Claim
    input:
      - {name: desk_id, type: example.desk.DeskId}
      - {name: owner_id, type: example.desk.OwnerId}
    outcomes:
      - name: not-yours
        when: caller.owner_id == input.owner_id
        when_related: {via: input.desk_id, predicate: label == \"closed\"}
        error: example.desk.Vetoed
      - name: no-desk
        when_related: {via: input.desk_id, exists: false}
        error: example.desk.NoSuchDesk
      - name: claimed
        error: example.desk.Locked
        payload:
          example.desk.Locked: {by: input.owner_id}
  - name: example.desk.Audit
    input:
      - {name: desk_id, type: example.desk.DeskId}
      - {name: owner_id, type: example.desk.OwnerId}
    outcomes:
      - name: owns-none
        when: caller.owner_id == input.owner_id
        when_related: {entity: example.desk.Desk, where: label == \"closed\", exists: true}
        error: example.desk.NoSuchDesk
      - name: audited
        emits: [example.desk.Stamped]
        payload:
          example.desk.Stamped: {by: input.owner_id}
events:
  - name: example.desk.Opened
    fields:
      - {name: desk_id, type: example.desk.DeskId}
  - name: example.desk.Relabelled
    fields:
      - {name: desk_id, type: example.desk.DeskId}
  - name: example.desk.Stamped
    fields:
      - {name: by, type: example.desk.OwnerId}
components:
  - component: example
    summary: Holds desks.
    owns:
      domains: [example.desk]
    accepts:
      commands: [example.desk.Open, example.desk.Veto, example.desk.Lock, example.desk.Stamp, example.desk.Claim, example.desk.Audit]
    publishes:
      events: [example.desk.Opened, example.desk.Relabelled, example.desk.Stamped]
    reached_by: in_process
";

const DESK_COMMANDS: [&str; 6] = ["Veto", "Lock", "Claim", "Audit", "Open", "Stamp"];

fn desk() -> EssIr {
    let raw = RawSpecFile::parse(DESK).unwrap();
    let spec = Specification::assemble([(Source::new("desk.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}"));
    compile(&spec, &SourceMap::new()).unwrap()
}

#[test]
fn every_caller_read_position_is_listed() {
    let ir = desk();
    for name in DESK_COMMANDS {
        let command = &ir.commands()[&format!("example.desk.{name}").parse().unwrap()];
        assert_eq!(
            ess_gen::http::caller_attributes(&ir, command),
            ["owner_id"],
            "{name}"
        );
    }
}

#[test]
fn the_openapi_operation_lists_a_caller_read_in_every_position() {
    let openapi = artifact(&desk(), "openapi");
    for name in DESK_COMMANDS {
        let start = openapi
            .find(&format!("/desk/commands/{name}:"))
            .unwrap_or_else(|| panic!("no operation for {name}: {openapi}"));
        let operation = &openapi[start..];
        let end = operation[1..]
            .find("\n  /")
            .map_or(operation.len(), |at| at + 1);
        assert!(
            operation[..end].contains("x-ess-caller:\n      - owner_id"),
            "{name}: {}",
            &operation[..end]
        );
    }
}

/// beyond10x/ess#636 at `ess/39`: a refusal of a related row that belongs to another caller's
/// account, `when_related: {via: input.parent_id, predicate: account_id != caller.account_id}`.
const ROW_GUARDS: &str =
    include_str!("../../../verify/ess-conformance/tests/fixtures/caller-row-guards.yaml");

fn row_guards() -> EssIr {
    let raw = RawSpecFile::parse(ROW_GUARDS).unwrap();
    let spec = Specification::assemble([(Source::new("caller-row-guards.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}"));
    compile(&spec, &SourceMap::new()).unwrap()
}

/// The `paths:` entry of the operation whose path ends in `/commands/<name>`.
fn operation<'a>(openapi: &'a str, name: &str) -> &'a str {
    let start = openapi
        .find(&format!("/commands/{name}:"))
        .unwrap_or_else(|| panic!("no operation for {name}: {openapi}"));
    let operation = &openapi[start..];
    let end = operation[1..]
        .find("\n  /")
        .map_or(operation.len(), |at| at + 1);
    &operation[..end]
}

#[test]
fn a_related_row_of_another_callers_account_is_refused_forbidden_and_names_the_attribute() {
    let ir = row_guards();
    let bind = &ir.commands()[&"example.g.Bind".parse().unwrap()];
    let statuses: Vec<(String, &str)> = bind
        .outcomes
        .iter()
        .map(|outcome| (outcome.name.to_string(), ess_gen::http::status(outcome)))
        .collect();
    assert_eq!(statuses[1], ("elsewhere".to_owned(), "403"), "{statuses:?}");
    assert_ne!(statuses[0].1, "403", "{statuses:?}");
    assert_eq!(ess_gen::http::caller_attributes(&ir, bind), ["account_id"]);
    let openapi = artifact(&ir, "openapi");
    let operation = operation(&openapi, "Bind");
    assert!(
        operation.contains("x-ess-caller:\n      - account_id"),
        "{operation}"
    );
    assert!(operation.contains("'403':"), "{operation}");
}

/// [`ROW_GUARDS`] with each `(from, to)` replaced, each `from` found exactly once, and `bound`
/// writing a literal account: the guard is then the only caller read of `Bind`.
fn row_guards_with(edits: &[(&str, &str)]) -> EssIr {
    let text = edits
        .iter()
        .chain([&(
            "account_id: {caller: account_id}}\n        emits: [example.g.Bound]",
            "account_id: \"unbound\"}\n        emits: [example.g.Bound]",
        )])
        .fold(ROW_GUARDS.to_owned(), |text, (from, to)| {
            assert_eq!(text.matches(from).count(), 1, "{from}");
            text.replacen(from, to, 1)
        });
    let raw = RawSpecFile::parse(&text).unwrap();
    let spec = Specification::assemble([(Source::new("caller-row-guards.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}"));
    compile(&spec, &SourceMap::new()).unwrap()
}

/// `name`'s operation lists `account_id` under `x-ess-caller`, read by the guard alone.
fn lists_the_guards_read(ir: &EssIr, name: &str) {
    let command = &ir.commands()[&format!("example.g.{name}").parse().unwrap()];
    assert_eq!(
        ess_gen::http::caller_attributes(ir, command),
        ["account_id"]
    );
    let openapi = artifact(ir, "openapi");
    let operation = operation(&openapi, name);
    assert!(
        operation.contains("x-ess-caller:\n      - account_id"),
        "{operation}"
    );
}

#[test]
fn a_caller_read_in_a_related_row_predicate_alone_is_listed() {
    let ir = row_guards_with(&[]);
    lists_the_guards_read(&ir, "Bind");
    assert!(operation(&artifact(&ir, "openapi"), "Bind").contains("'403':"));
}

#[test]
fn a_caller_read_in_a_row_set_guard_is_listed_and_refused_forbidden() {
    let ir = row_guards_with(&[(
        "        when_related: {via: input.parent_id, predicate: account_id != caller.account_id}\n",
        "        when_related: {entity: example.g.Parent, where: {all: [parent_id == input.parent_id, account_id == caller.account_id]}, exists: false}\n",
    )]);
    lists_the_guards_read(&ir, "Bind");
    let bind = &ir.commands()[&"example.g.Bind".parse().unwrap()];
    assert_eq!(ess_gen::http::status(&bind.outcomes[1]), "403");
}

#[test]
fn a_caller_read_in_a_set_effects_where_is_listed() {
    let ir = row_guards_with(&[
        (
            "    may: [example.g.Open, example.g.Bind]",
            "    may: [example.g.Open, example.g.Bind, example.g.Rename]",
        ),
        (
            "\nerrors:\n",
            "\n  - name: example.g.Rename
    input: [{name: moved_to, type: String}]
    outcomes:
      - name: renamed
        updates: example.g.Parent
        instances: {where: account_id == caller.account_id}
        sets: {account_id: input.moved_to}
        emits: [example.g.Renamed]
        payload:
          example.g.Renamed: {moved_to: input.moved_to}
errors:\n",
        ),
        (
            "events:\n",
            "events:\n  - name: example.g.Renamed\n    fields:\n      - {name: moved_to, type: String}\n",
        ),
        (
            "      commands: [example.g.Open, example.g.Bind]\n    publishes:\n      events: [example.g.Opened, example.g.Bound]",
            "      commands: [example.g.Open, example.g.Bind, example.g.Rename]\n    publishes:\n      events: [example.g.Opened, example.g.Bound, example.g.Renamed]",
        ),
    ]);
    lists_the_guards_read(&ir, "Rename");
}

const VIEW_ROWS: &str =
    include_str!("../../../verify/ess-conformance/tests/fixtures/caller-view-rows.yaml");

/// The `paths:` entry of the view route whose path ends in `/views/<name>`.
fn view_route<'a>(openapi: &'a str, name: &str) -> &'a str {
    let start = openapi
        .find(&format!("/views/{name}:"))
        .unwrap_or_else(|| panic!("no route for {name}: {openapi}"));
    let route = &openapi[start..];
    let end = route[1..].find("\n  /").map_or(route.len(), |at| at + 1);
    &route[..end]
}

#[test]
fn a_view_selecting_rows_by_a_caller_attribute_lists_it_and_takes_no_parameter_for_it() {
    let raw = RawSpecFile::parse(VIEW_ROWS).unwrap();
    let spec = Specification::assemble([(Source::new("caller-view-rows.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("{errors}"));
    let ir = compile(&spec, &SourceMap::new()).unwrap();
    let view = &ir.views()[&"example.v.MyNotes".parse().unwrap()];
    assert_eq!(
        ess_gen::http::view_caller_attributes(&ir, view),
        ["account_id"]
    );
    let openapi = artifact(&ir, "openapi");
    let route = view_route(&openapi, "MyNotes");
    assert!(
        route.contains("x-ess-caller:\n      - account_id"),
        "{route}"
    );
    assert!(!route.contains("name: account_id"), "{route}");
}
