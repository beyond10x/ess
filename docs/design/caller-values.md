# The caller as a value source and a guard operand

Source format `ess/16`, suite format `ess-conformance/26` and `/27`, beyond10x/ess#168. Source format
`ess/39` opens every guard that reads rows, beyond10x/ess#636, and a view's `filter:`
(`story:a-view-selects-rows-by-a-caller-attribute`), with suite format `/66` and `/67`.

## The problem

Many commands take a value from the authenticated caller rather than from the request: a record is
created in the caller's account, or an action is permitted only when the caller is the agent stored
on the record. Before `ess/16` an actor declared `name`, `may` and `naming` and nothing else, and no
value source read it. The only way to write the account was `{generated: true}`, which a suite checks
for shape only, so an implementation that wrote any account passed. Making the account an input
would make the caller its authority, which is exactly what the implementation does not allow.

## The construct

```yaml
actors:
  - name: demo.notes.AccountUser
    attributes:
      - {name: account_id, type: demo.notes.AccountId}
      - {name: agent_id, type: demo.notes.AgentId}
    may: [demo.notes.CreateNote, demo.notes.EditNote]
commands:
  - name: demo.notes.CreateNote
    outcomes:
      - name: created
        creates: demo.notes.Note
        instance: note_id
        sets: {account_id: {caller: account_id}, agent_id: {caller: agent_id}, text: input.text}
  - name: demo.notes.EditNote
    outcomes:
      - name: forbidden
        when_subject: {predicate: agent_id != caller.agent_id}
        error: demo.notes.NotYourNote
      - name: edited
        updates: demo.notes.Note
        instance: note_id
```

| Piece | Rule |
|---|---|
| `attributes:` on an actor | typed fields (`Field`), one declaration per name, types that resolve; source `ess/16` |
| `{caller: <attribute>}` | a `payload:` or `sets:` source, top level or a nested-mapping leaf; the attribute's type must be assignable to the target or cross a declared conversion |
| `caller.<attribute>` | an operand of `==` or `!=` in `when:` (against an input field) or `when_subject:` (against a stored field or `input.<field>`), the other side a field of the same declared type, `Optional` aside; from `ess/39` also in every guard that reads rows: a `when_related:` predicate, each element of its `all:`, a row set's `where:` and `forall:`, and the `where:` of an `instances:` or `affects:` set effect, against a field of the row or `input.<field>` |
| which attributes a command can read | the ones **every** actor whose `may` names it declares, at one type |

### Why every actor

Which actor sends a command is not known when the document is read. A command whose actors disagree
— one declares `account_id`, another does not — would read nothing for the second one, so it is
refused (`conflicting_declaration`) where it reads the attribute, naming the actor that lacks it. A
command no actor may invoke has no caller at all (`undeclared_reference`).

### Why only `==` and `!=` against a field

The issue asks for two things: a value copied from the caller, and "the caller is (not) the record's
agent". The second is an equality between the caller and a field. Ordering, text operators and
literals over a caller attribute (`caller.role == admin`) are a different construct — role-based
authorization — that a suite cannot witness from both sides by choosing between two callers, and
they are refused (`unobservable_fact`) rather than admitted half-checked. The expression checker
compares representations (a `Uuid` account and a `String` text are both text), so the declared
types of the two sides are compared as well (`type_mismatch`).

### Compatibility

`caller` is not a source keyword. `{caller: <text>}` is recognised by its exact shape — one key
holding a text — and a document below `ess/16` whose struct happens to have that shape reads it back
as the nested mapping it was (`caller_value::read_below_ess_16`). A `caller.<member>` path keeps
meaning a member of an input (in `when:`) or stored field (in `when_subject:`) named `caller`. Actor
attributes and a `caller.` operand below `ess/16` are refused with `unsupported_format_version`.

### The guards that read rows (`ess/39`)

A command states "the related row exists, but it belongs to another caller's account" with the same
operand over the row it reads (beyond10x/ess#636):

```yaml
      - name: elsewhere
        when_related: {via: input.parent_id, predicate: account_id != caller.account_id}
        error: example.g.ParentNotFound
```

The whole caller column of grid R opens for the positions that read rows, under the rules above:
a `when_related:` predicate and each element of its `all:`, a row set's `where:` and `forall:`
(`when_related: {entity: …, where: account_id == caller.account_id, exists: false}`), and the
`where:` of an `instances:` or `affects:` set effect (`instances: {where: account_id ==
caller.account_id}`). Each position reads `caller.<attribute>` only as one side of `==` or `!=`
against a field of the row or `input.<field>`; the caller's rules run before the position's typed
check (`caller_value::row_guard`), so an attribute an actor lacks is refused as in `when_subject:`,
its hint naming the actor, and an ordering or a literal is `unobservable_fact`. A row whose entity
declares a field named `caller` keeps reading it. Below `ess/39` each such read is refused as
`unsupported_format_version` naming `ess/39`. A related or row-set refusal guarded so is
`decided_by_caller`; a set effect's `where:` selects rows and decides no branch. The interpreted
target reads the caller the command is sent as in each of these positions, a row set and a set
effect included. A value's selector (`{related: {entity, where}}` in `sets:` or `payload:`) reads
no caller.

### A view that selects rows by a caller attribute (`ess/39`)

A view answers each reader its own rows with the same operand over its source row:

```yaml
views:
  - name: example.v.MyNotes
    source: example.v.Note
    consistency: read_your_writes
    filter: account_id == caller.account_id
```

A view filter is one more row-reading position of the caller column, under the same rules: one side
of `==` or `!=` against a field of the source row, alone or under `all:` and `any:`, checked by
`caller_value::view_filter` before the filter's typed check. The readers stand for the senders: the
actors whose `may` names the view are the callers a read is sent as, so every one of them declares
the attribute (`conflicting_declaration`, the hint naming the actor that lacks it), and a view no
actor may read has no caller to read (`undeclared_reference`). Below `ess/39` the read is refused as
`unsupported_format_version` naming `ess/39`. The attribute is no view parameter: an `ess-http/1`
route takes none for it, and the OpenAPI operation names it under `x-ess-caller`.

## Compilation

`ResolvedActor::attributes` carries each attribute's resolved type; `ResolvedPayloadValue::
CallerAttribute { attribute, type_ref }` is the value source; guards keep their `caller.` paths.
`ResolvedOutcome::decided_by_caller` records that the caller decides a branch: its guard reads the
caller (from `ess/39` a `when_related:` predicate or a row-set guard included), or it is an unguarded refusal (`otherwise`) after an accepting branch whose guard does, the
way the issue states the rule ("permitted only to the note's agent"). All three are
left out of the IR document when absent, so a model without them keeps its bytes.

## Projections

| Consumer | What it does |
|---|---|
| `ess-gen` HTTP status | a refusal the caller decides (its guard reads the caller, or it is the `otherwise` refusal after an accepting branch guarded on the caller) answers `403` (`http::FORBIDDEN`), ahead of the `409`/`422` its condition would otherwise give |
| `ess-gen` `OpenAPI` | every operation names the caller attributes it reads under `x-ess-caller`, the guards that read rows included (`ess/39`), and a view route those its `filter:` reads, which it takes no parameter for, beside `x-ess-may-invoke`; like that one it is an annotation, because the model states what a credential carries and not how a caller proves it |
| `ess-gen` documentation | an actor's section lists what its credential carries |
| Entity Runtime | refuses a caller value or guard with `CallerUnsupported`, a `when_related:` predicate included: entity-core decides from a command's arguments and the stored row and has no operand for who sent the command. A row-set guard or a set effect reading the caller keeps its own `RowSetUnsupported` or `SetEffectUnsupported` |
| `ess-synth` | a command's behaviour reads a caller value through the `Context` port, a `when_related:` predicate and a row-set guard's selector reading the caller included; a set effect stays owed by its own name. A view query whose `filter:` reads the caller reads each such attribute through the `Context` port once, before the rows, and refuses a read sent as no caller that states it, naming the attribute and the view, as the interpreted target does. A served surface is handed the authenticated `Caller` and enforces its actor's grant before the port runs, answering `403` `{refused: "not granted", actor}` otherwise (beyond10x/ess#265); without a served surface, actor grants stay refused with `NeedsCallerIdentity` |
| `ess-diff` | reports a changed source through `describe()` ("the caller's account_id"); an added or removed actor attribute is not yet a delta of its own |

## Conformance

### The protocol

A command step carries `caller`: the attribute values of the caller it is sent as, for every
attribute its actor declares, and nothing where it declares none. `SemanticCommandRequest::caller`
and `AbsentInputRequest::caller` hand them to the target (`None` when the step names no caller). The
target sends the command authenticated as a caller carrying exactly these values, or answers
`TargetError::unsupported` — never the command sent as someone else. The reference targets
(`billing`, `oracle-fixture`) declare no attributes and answer `unsupported` to a step that names a
caller.

A suite with a `caller` takes `ess-conformance/26` (ordinary) or `/27` (coverage), the round-3 pair
`leaf_payloads` registered; `caller_values` is the construct module (`used_by`, `admit_format`), and
admission refuses the key below /26 (`UnsupportedVocabulary`). An older reader would ignore the field
and send every command as whoever it is configured to be, asserting the refusal and the account
against the wrong caller. The Go and TypeScript runtimes execute /26–/27
(beyond10x/ess#188).

A read of a view that selects its rows by a caller attribute is sent as a caller too. Its
`read_as` step carries `caller`, the attribute values of the caller the reads after it are sent
as, and `SemanticViewRequest::caller` hands them to the target with each read; the target reads
authenticated as that caller, or answers `TargetError::unsupported`. A read of such a view sent as
no caller is refused by the interpreted target naming the view and the attribute, never answered
with another caller's rows. Such a suite takes `ess-conformance/66` (ordinary) or `/67`
(coverage); `view_caller` is the construct module, and admission refuses the key below /66. An
older reader would send each read without the caller and blame the target for the rows of the
wrong account. The Go and TypeScript runtimes send the caller with each read.

### Synthesis

Nothing else in synthesis knows what a caller is, and nothing has to (`synthesize/caller.rs`):

1. Two callers, `first` and `second`, are chosen: for each actor, one value per attribute it
   declares, from that actor's type for it, by the witness builder, at a distance (`1 << 18`) no
   input witness reaches. Two actors may declare one name at different types for commands of their
   own, so each command step carries the values of the actor that sends it.
2. Under an **assignment** — which caller sends each command — every caller read is a constant. The
   IR is read with the assigned caller's values written in (`EssIr::with_commands_rewritten`): a
   `{caller: …}` becomes the literal, a guard's `caller.<attribute>` the literal fact at the
   attribute's own type (a `Boolean` is a Boolean fact and a number a number, so it compares equal
   to a stored field or input of that type). From `ess/39` the guards that read rows are written
   the same way, each over its own rows: a `when_related:` predicate and each `all:` element, a
   row set's `where:` and `forall:`, and a set effect's `where:`. That model is synthesized by the
   ordinary path, so the related row another caller's account holds is arranged as `first` and the
   command refused to `second`.
3. Every command step of the result is marked with its assigned caller.

The suite is the assignment that sends everything as `first`. A branch it cannot reach — the refusal
for a caller who is not the record's agent, where `first` made the record — comes from the assignment
that sends the command under test as `second` and everything that arranges it as `first`, and its
refusal is dropped. So the #168 refusal is witnessed with two callers: `first` creates the note,
`second` edits it and must be refused.

Then every scenario that sends a command reading the caller runs again **in the same scenario** with
the callers' roles swapped: `second` creates a note and must record `second`'s account; `first` edits
`second`'s note and must be refused. An implementation that records one fixed account, or admits one
caller by name, fails the half in which that caller's role is the other one. Scenario ids stay the
ones the model obliges; no new id family is needed.

The second run renames every instance and instant it binds (`-swapped`). It also draws a fresh value
for every literal identity it sends, whether the command creates that instance or a branch names the
input as the instance it acts on (#275, #465), and replaces every copy of it: an event payload, a
view row or parameter, an error field. A target may arrange an addressed record itself, for an
`external:` outcome it is forced into, so the first run's literal would name a record the first run
already had arranged. A struct identity is fresh in every member (#430). Where the type has no value
left — the one row of a singleton entity — the scenario takes the one-row route or keeps its first
run with a note, and never sends one identity twice. An `observed` reference is
read by the runner from the **first** occurrence of its event in the scenario — the first run's — so
the second run captures the field itself, right after the step that first expects the event, and
reads the capture instead. A scenario with a fixture prelude, a retained replay or a periodic check
keeps its first run only, because those steps are once per scenario. So does a scenario whose
second run asserts over every row of a view rather than over the rows it made — an expectation on an
aggregate view, a `counts`, `ranked` or `at` expectation, or an `excludes` that names no row:
appended, it would be read over both runs' rows. Such a scenario loses the swapped half: it still
asserts `first`'s values where they are read, but no longer shows they are the sender's rather
than fixed.

A view that selects its rows by a caller attribute is read the same way (`ess/39`). Under an
assignment its filter is written with the caller that reads it — the uniform readings' one caller,
and in a mixed reading the one that arranges (`first`, `second` in the back run and the reversed
crossing) — and every read of it is sent as that caller:
the `read_as` step in force gets its `caller`, or one naming the view's lowest-named reader is put
before the read. A read a later pass writes (a read grant, a disclosure cell) is sent as `first`;
a read the scenario expects refused to an actor the grant does not name, or to no actor, is left
as it is. So the first run reads `first`'s rows as `first`, and the swapped run `second`'s as
`second`. Where the filter pins a field to the caller (`account_id == caller.account_id`, alone or
under `all:`), the swapped run also requires each row the first run's reads showed `first` absent
from its own read: a target that answers every caller every row fails there. Under `any:` or with
`!=` a row may be shown to both callers, and nothing is required absent.

What a reading computes is shared wherever it does not depend on the caller's values. Each model
keeps its witness answers and the rows it made for as long as a synthesis reads it
(`witness_memo`, `synthesize/made.rs`), and a witness question is known by the command's content,
so a command no caller read rewrites asks the same question under either reading. With no
caller-reading command both callers read one model, which therefore answers both whole readings
and every focused run. With one, `first` and `second` are two models, each with a memory of its
own that every reading on it shares: its whole reading, its focused runs and the one-time
follow-up cells (`synthesize/disclosure.rs`), which fall back to the two readings where the model
itself reaches no branch. Per assignment is only what the caller's values change: the outcomes
whose guard or value reads the caller, and the arrangement of the rows they read. A test bounds
it: one read adds no search a model already answered and stays within twice the searches of the
same model without the read (`synthesize/caller.rs`, the test
`one_command_that_reads_the_caller_costs_a_constant_factor_of_the_model_without_the_read`).

### Authored scenarios

An authored act states the caller it is sent as under `caller:`, in `ess-scenario/5`. Each value is
a literal of the attribute's declared type, or `{$instance: name}` for an instance arranged with
`setup:`, whose identity the file states; both compile into the step's suite/26 `caller`, so no
suite format moves. A captured identity is refused: the target mints it while the scenario runs,
and the step carries a caller's values as the suite writes them. Resolving one at run time would
need a reference in `caller`, which is a new suite major and a change to every runner, so it waits
for a scenario that needs it. Authoring refuses an attribute the actor does not declare and a
required attribute the command reads that the act leaves unstated, naming the attribute and the
command; an act with no `caller:` sends none and keeps its suite's bytes. Earlier scenario versions
refuse the key, so a document only `/5` can read says so in its header.

A command sent as no caller that reads one is `unsupported` on the interpreted target, with a reason
naming the attribute and `caller:`.

### Stated limits

- A caller attribute of a struct or collection type is readable and compiles, but synthesis leaves
  it undetermined: the literal it would be written as does not exist.
- The swapped run is appended to one scenario, so a view expectation of the second run is read over
  the first run's rows as well. The second run is left out where one of its expectations is answered
  by rows it did not make: any expectation on an aggregate view; a `counts`, `ranked` or `at`
  expectation; and an `excludes` that names no row — neither the source's identity field nor an
  instance or observed value — such as "no row with this text", which the first run's row falsifies.
  What remains is `contains` (a floor), `excludes` of one named row, and `satisfies`/`changed_by`,
  which synthesis writes only for predicates every row of the model satisfies.
- Synthesis runs the ordinary path twice, and twice more for each command that reads the caller.
