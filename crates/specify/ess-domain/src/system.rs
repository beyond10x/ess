//! The whole specification: one system, its domains, and every type in it.
//!
//! A [`SystemSpec`] is what the rest of the toolchain compiles, generates from and checks against.
//! It carries three things a domain cannot know on its own:
//!
//! | | why it lives here |
//! |---|---|
//! | [`FormatVersion`] | the language the document is written in, refused rather than guessed |
//! | [`TypeRegistry`] | every type from every domain, so a reference resolves without knowing who declared it |
//! | the domain list | so [`SystemSpec::owner_of`] can answer who owns a name — the question every later validation asks |
//!
//! # A specification is not a file
//!
//! Design §24 asks for large specifications to be decomposable:
//!
//! ```text
//! ess/
//! ├── system.yaml          <- the header: system, version, format
//! └── domains/
//!     ├── invoice.yaml
//!     └── email.yaml
//! ```
//!
//! So the unit this module models is the [`SpecPart`] — one source's contribution — and a
//! [`Manifest`] of parts that [`SystemSpec::merge`] compiles into one graph. Every declaration
//! remembers which [`Source`] it came from, so a name declared twice is refused with both files
//! named rather than with one silently winning.
//!
//! No file is opened here. A [`Source`] is a label, not a path to read: reading a directory belongs
//! to the compiler crate, and keeping it out means this crate stays clock-free, IO-free and
//! testable from string literals.
//!
//! # The version that matters
//!
//! Design §23 versions several things. Two of them are here: the **format** (`ess/1`) and the
//! **system** (`billing/v3`). A format this build does not implement is refused with an instruction
//! to upgrade the tooling, because a later format may mean something different by the same words —
//! the same rule, and the same reasoning, as `ess_primitives::protocol::is_supported_major`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;
use std::str::FromStr;

use ess_primitives::error::{ParseError, ValidationCode, ValidationError, ValidationErrors};

#[cfg(test)]
use crate::domain::RawDomainSpec;
use crate::domain::{DomainSpec, MemberKind};
use crate::name::{Naming, QualifiedName, Version};
use crate::types::{NamedType, TypeBody, TypeRef, TypeRegistry};

/// Specification format major versions this build implements.
pub const SUPPORTED_FORMATS: &[u32] = &[
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
    27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40,
];

/// What one specification format admits that the format before it did not.
///
/// One row of [`FORMAT_HISTORY`]. `ess specify formats` prints it, and `cargo xtask
/// format-history` renders the `ess/` table of `website/docs/reference/spec-versions.md` from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatHistoryEntry {
    /// The format's major version, `N` in `ess/N`.
    pub major: u32,
    /// The release that first shipped it, or `None` while no release has.
    pub release: Option<&'static str>,
    /// The constructs it admits, one sentence each. Never empty.
    pub added: &'static [&'static str],
    /// Rules that read a document differently from this format on, one sentence each.
    pub stricter: &'static [&'static str],
}

/// Every format in [`SUPPORTED_FORMATS`], in the same order, with what it added.
///
/// The only record of what each `ess/N` added that ships inside `ess`. A row missing, extra, out of
/// order or with nothing added is a build error (the assertion below).
pub const FORMAT_HISTORY: &[FormatHistoryEntry] = &[
    FormatHistoryEntry {
        major: 1,
        release: Some("0.1.0"),
        added: &["The first format: types, entities, commands, events, errors, views, actors, components, bindings and topology."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 2,
        release: Some("0.20.0"),
        added: &["Finite `Binary64` fields, distinct from integer and decimal values."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 3,
        release: Some("0.23.0"),
        added: &["`when_subject_state`; binding accessors into an event envelope."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 4,
        release: Some("0.23.0"),
        added: &["Error wire names; command response fields mapped into event payloads."],
        stricter: &["Emitted payload ownership is explicit and complete; below `ess/4` an emitted payload keeps its sparse semantics."],
    },
    FormatHistoryEntry {
        major: 5,
        release: Some("0.27.0"),
        added: &["An enum variant's own `wire`, `display`, `summary` and `code`."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 6,
        release: Some("0.28.0"),
        added: &["An input guard beside an external cause; `when_subject` over an enum field; `preserves`."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 7,
        release: Some("0.29.0"),
        added: &["`replays`; an effect-free named error as the default of subject-state branches."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 8,
        release: Some("0.34.0"),
        added: &["The string operators `starts_with`, `ends_with` and `contains`."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 9,
        release: Some("0.34.0"),
        added: &["`when_subject: {predicate: …}` over the subject's stored fields."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 10,
        release: Some("0.34.0"),
        added: &["Aggregate views: `aggregate:` and `group_by:`."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 11,
        release: Some("0.34.0"),
        added: &["`alphabet:`, input `example:`, and `.count` on a `String`."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 12,
        release: Some("0.34.0"),
        added: &["`outcome_groups:`, one refusal declared once for many commands."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 13,
        release: Some("0.35.0"),
        added: &["`fixture_inputs:` on a command."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 14,
        release: Some("0.36.0"),
        added: &["Value expressions in `payload:` and `sets:`."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 15,
        release: Some("0.37.0"),
        added: &["Outcome shapes, `input.` in subject guards, case-insensitive comparison, `prefix:`, `Json`, `presence:`, and aggregates over `Optional` fields."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 16,
        release: Some("0.38.0"),
        added: &["`input_absent:`, `existing_instance:`, actor `attributes:`, view `paging:`, bounded retry, `instances:` and `affects:`."],
        stricter: &["A guard that cannot hold because every way it could hold needs an input that is not `Optional` to be absent (`not defined(f)`, `missing(f)`) is refused as a type mismatch; below `ess/16` it validates as before."],
    },
    FormatHistoryEntry {
        major: 17,
        release: Some("0.39.0"),
        added: &["`returns: true` on an outcome."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 18,
        release: Some("0.41.0"),
        added: &["Several states in `when_subject_state:`, `state` in `when_subject`, `when_related:`, and a binding's delivery context."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 19,
        release: Some("0.46.0"),
        added: &["`payload:` sources for the fields of the error an outcome reports."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 20,
        release: Some("0.49.0"),
        added: &["`state`, the related row's held lifecycle state, in a `when_related:` predicate."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 21,
        release: Some("0.53.0"),
        added: &["`one_time_response:` names required String response fields whose values may be disclosed only by their originating response."],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 22,
        release: Some("0.53.0"),
        added: &[
            "A `when_related:` guard's `via: input.<field>` may name an `Optional<…>` input, checked only when present; a command may guard on several related rows named by its input, each with its own `exists: false`.",
            "A `{related: …}` value may read through an `Optional<…>` reference, absent where it is, or across two references: `via: [<field>, <field of the row it names>]`.",
            "An `affects:` entry may move the records it selects: `moves: <Entity>.<transition>`, skipping a selected record outside the move's `from` states (beyond10x/ess#229); below `ess/22` it is refused naming `ess/22`.",
            "An event binding may carry `when.where`, a finite condition over the event payload; it invokes only when the condition holds, and an Optional member the condition proves present may fill a required input.",
            "An actor's `may:` may name a view, which only the actors naming it may read.",
            "On the right of a comparison an unquoted word naming a field of the place is that field (`{fact: x}` written back); a plain `when:` reads `input.<field>`; two `Timestamp` fields compare as instants (`as: timestamp`); identity inputs compare only by `==` and `!=`; the right side may be one fact moved by one constant, `upper <= lower + 5` or `expires_at <= issued_at - 24h` (`{offset: {fact, add|subtract}}` written back), compared exactly for an `Integer` and by elapsed seconds for a `Timestamp`; `<text>.utf8_bytes` on either side of a comparison is the UTF-8 byte length of a `String` (`{utf8_bytes: <text>}` written back), refused in every other position and below `ess/22`, while a struct member named `utf8_bytes` keeps its meaning.",
            r#"A union variant may be declared with no payload (`Open:`): a unit variant, written on the wire as its tag alone (`{"kind": "Open"}`) and generated as a unit enum variant; below `ess/22` it is refused naming `ess/22`."#,
            "`on_failure:` may select its policy per refusal of the invoked command: `drop`, `retry` and `escalate` keyed, each with `outcomes:` or `except:`, exactly one `except:` as the explicit fallback.",
            "An aggregate may declare `where:`, the rows of its group one measure reads (beyond10x/ess#363); below `ess/22` it is refused at the `where:` naming `ess/22`.",
            "A `sets:` or `payload:` value may read `input.<path>`, a member of a struct input, absent where an `Optional` on the path is; `{input: <path>, else: …}` falls back where it is, and `else:` may read another input required along its whole route.",
            "`distinct: {in, as, by}` holds when no two elements of a list share a key, the element or one scalar member, compared exactly or as instants (`kind:` written back); below `ess/22` it is refused naming `ess/22`.",
            "A `when_related:` guard may test the rows a selector selects — `{entity, where}` with `exists`, `count` or `forall` — and a value may read one field of the one row a selector selects — `{related: {entity, where, field}}` (beyond10x/ess#228, #299); below `ess/22` the guard is refused naming `ess/22`, and the value keeps its nested-mapping meaning.",
            r#"A command guard — its `when:`, `when_subject:` or `when_related:` predicate — may hold an instant to a calendar window at UTC or a fixed offset, `window: {at: now | <Timestamp field>, days: [mon, …], from: "HH:MM", to: "HH:MM", offset: Z | ±HH:MM}`; a named time zone is refused, so a window does not follow daylight saving."#,
            "An `external:` refusal marked `compensates: true` changes the record its `instance:` names — `moves:` or `updates:` with `sets:` — and then answers its error (beyond10x/ess#197); every unmarked refusal still changes nothing, and below `ess/22` the marker is refused naming `ess/22`.",
        ],
        stricter: &["An outcome declaring `returns: true` is answered `200` with the command's response under `response`, in the `OpenAPI` projection and the synthesized Rust and Go servers; below `ess/22` it keeps `202` and no `response` member."],
    },
    FormatHistoryEntry {
        major: 23,
        release: Some("0.54.0"),
        added: &[
            "An `updates:` whose `sets:` writes the entity's identity re-keys the record: the row read under `instance:` comes to rest under the written identity, every field `sets:` does not name carried over, and the old identity names nothing (beyond10x/ess#429).",
            "The command must declare its collision answer, a refusal guarded by `when_related: {entity: <the entity>, where: <identity> == input.<field>, exists: true}` over the input the identity is written from, or validate refuses the outcome as `missing_declaration`; the identity write is refused by name beside `compensates:`, in a create-or-update pair, on an entity a declared relation carries and on a struct identity, and below `ess/23` it is refused naming `ess/23`.",
            "A value may read the held lifecycle state, `{subject: state}`, wherever `{subject: …}` is admitted — an error payload, an event payload and `sets:` — the state before the move (beyond10x/ess#458); below `ess/23` it is refused naming `ess/23`.",
            "`deletes:` takes `instances:`, removing every stored row a filter selects and counting them with `{count: changed}`; an `affects:` entry may declare `deletes: <Entity>` over an entity of the outcome's own domain, and `affects:` is admitted beside a `deletes:` subject (beyond10x/ess#452).",
            "An enum may declare typed variant attributes, `attributes: [{name, type}]`, each variant filling them with typed literals; guards, invariants and view filters read `<fact>.<attribute>`, lowered to variant membership (beyond10x/ess#450).",
            "A refusal selected by `when_subject: {predicate: …}` asserts the whole record unchanged, as a state-guarded refusal does, and a predicate on `state` is witnessed in each state it claims that no earlier branch answers (beyond10x/ess#461).",
            "Synthesis scopes a row-set selector by an equality between a `String` or `Uuid` member of a struct identity and the input or the subject, `at.region == input.place.region`, reads each row's literal identity member by member, arranges its decoys under other identities and never creates an identity a row already carries; the whole-struct `at == input.place` stays a type mismatch, and below `ess/23` such a selector validates and is refused by synthesis as unscoped, as before (beyond10x/ess#463).",
            "A row-set selector that compares with the input is decided on a command that also names an existing record through the input, an update, a delete or an upsert; below `ess/23` such a branch stays refused (beyond10x/ess#462).",
            "An `affects:` entry may write one record per element of an input list with `each: {in: input.<list>, as: <name>}` and `instance: <name>.<member>`: it updates the record an element names when it is held and creates it in the initial state when not, admitted only where a declared `distinct:` keeps that member distinct (beyond10x/ess#459).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 24,
        release: Some("0.58.0"),
        added: &[
            "`undeclared_fields: ignored | refused` (default `refused`) on a `kind: struct` type and on a command with a non-empty `response:`, where it governs the response only: `ignored` admits fields the declaration does not declare, while every declared field stays required and typed; the key is refused by name on a command without `response:` (`missing_declaration`), on an event, an error and every other declaration, and below `ess/24` it is refused naming `ess/24` (beyond10x/ess#500).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 25,
        release: Some("0.60.0"),
        added: &[
            "A create-or-update command may select among its update branches with `when_subject:` predicates over the stored row's fields and held state beside an `unknown_instance:` branch that `creates:` the row: the creating branch answers an identity no row carries, before any predicate reads a row, and the predicates must partition the stored rows alone; below `ess/25` the pairing is refused as `conflicting_declaration`, its hint naming `ess/25` (beyond10x/ess#530).",
            "An outcome with `instances:` may publish an event once per row it changed, listed in `emits:` as `{event: <name>, each: changed}` with an optional `when_state:` naming the states a row held before the outcome; its payload reads that row with `{changed: <field>}` and `{changed: state}`, as it was before the outcome, and occurrences follow in ascending order of identity; the entry is refused by name on any other outcome, and below `ess/25` it is refused naming `ess/25` (beyond10x/ess#531).",
            "An `external:` refusal may declare `before_row: true`: the implementation decides it from the request alone, before it reads the addressed row, so it answers at step 2 of the precedence order, among the input-guarded refusals in declaration order, before existence and the held state, and the branches the held state selects may be declared after it; the key is refused as `conflicting_declaration` on a branch that is not `external:`, on one naming no `error:`, beside `compensates: true`, where the error payload reads a row, declared after a branch a later step answers and on a command with a `when_related:` branch, and below `ess/25` as `unsupported_format_version` naming `ess/25` (beyond10x/ess#534).",
            "A command guard may compare a text fact with its surrounding ASCII whitespace removed, `{trimmed: {<text operator>: …}}` around `equals`, `in`, `equals_ignore_case`, `in_ignore_case`, `starts_with`, `ends_with` or `contains`; below `ess/25` it is refused naming `ess/25`, and outside a command guard as `unsupported_construct` (beyond10x/ess#532).",
            "A view whose filter is the one comparison `<identity> == param.<name>` may declare `absent: {row: {<field>: <literal>…}}`, its answer for an identity no row carries: one default row holding the requested identity, each literal typed as a `sets:` literal is, and nothing in the `Optional` fields it leaves out; refused as `conflicting_declaration` on any other filter, beside an aggregate or `paging:`, and on the identity field in `row:`, as `missing_declaration` where a required projected field has no value, and below `ess/25` as `unsupported_format_version` naming `ess/25` (beyond10x/ess#533).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 26,
        release: Some("0.62.0"),
        added: &[
            "A named `external:` refusal of a command that addresses an existing row, `before_row: true` included, changes nothing on that row: its scenario snapshots the complete row before forcing the branch and requires it unchanged afterwards, as a held-state refusal's does, so a target that deletes or rewrites the row on the forced branch fails; a `compensates: true` refusal keeps its read-back of the declared change, and below `ess/26` the scenario keeps its bytes (beyond10x/ess#587).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 27,
        release: Some("0.63.0"),
        added: &[
            "One precedence rule: a branch answers in the order of what it must read, the request alone (the input-guarded refusals and an `external:` refusal marked `before_row: true`), then whether the addressed record exists (`existing_instance:` on every command, then `unknown_instance:`), then what it holds (`when_subject_state:`, `when_state_changes:`, `when_subject:`, then `wrong_state:`), then the rows around it (every `exists: false` over a row the input or a stored field names, in declaration order, then every present related row's and row set's refusal), then the accepting and external branches, and within one step the first declared whose condition holds; a missing row the input names, which answered before everything else below `ess/27`, answers after the addressed record's existence and held state, `existing_instance:` on a command reading a related row answers with the addressed record's existence, and a `when_related:` refusal answers before every accepting branch on every command; below `ess/27` every command keeps the order and the answers it had (`docs/design/generic-language-features.md` § G4, beyond10x/ess#554).",
            "Under the one precedence rule every guard pair once refused for want of an order validates and is answered at its steps: `when_related:` beside `when_subject:`, `when_subject_state:`, `when_state_changes:`, `input_absent:`, `wrong_state:` in any composition and an `external:` marked `before_row: true`; `when_subject:` beside `when_subject_state:`; `wrong_state:` beside explicit subject-state guards, closing the held-state step; and two refusals over one related row that both hold, the first declared answering; below `ess/27` each pair stays `conflicting_declaration`, its hint naming `ess/27` (beyond10x/ess#554, beyond10x/ess#282).",
            "A creating `unknown_instance:` branch may pair with a branch that preserves the record its input names (\"ensure the record exists\"): the creation answers at step 2 of the one precedence rule for an identity no record carries, and the preserving branch every stored one; a `deletes:` sibling stays refused, and below `ess/27` the pairing keeps its `conflicting_declaration`, its hint naming `ess/27` (beyond10x/ess#535).",
            "A binding condition and a binding selection `where` may compare a `Boolean` leaf with `true` or `false`, `event.<path> == false` or `item.<path> != true`, beside the String and enum comparisons and under `all`/`any`/`not`; a definite comparison proves its path present as any comparison does, and the condition's IR read of such a leaf is `{kind: boolean}`. A text literal against a Boolean leaf stays `type_mismatch` and a bare Boolean path stays outside the bounded fragment; below `ess/27` the comparison is refused as `unsupported_format_version` naming `ess/27`, and a Boolean leaf read only by `defined(...)` keeps `{kind: other}` and its bytes (downstream report, 2026-10-18).",
            "A command guarding on a related row (`when_related:`) may declare an `unknown_instance:` branch for the row it addresses through its input: the one precedence rule places it: the input-guarded refusals, then the unknown addressed identity, then the held state, then an `exists: false` over the row the input names and the present related row's predicates; below `ess/27` the pairing is refused as `conflicting_declaration`, its hint naming `ess/27`.",
            "`shorthand: <field>` on a `kind: struct` type: a value of the struct may be written as that field alone, so with `shorthand: op` the scalar `getIssue` is the value `{op: getIssue}`, every writer the model generates writing the long form; the field must be declared, required and a scalar on the wire (a primitive other than `Json`, an enum, or a newtype over one of those), and every other field `Optional`, each breach refused by name at `<type>.shorthand`; the key is refused as `unsupported_construct` on a newtype, an enum, a union and every declaration that is not a type, and below `ess/27` as `unsupported_format_version` naming `ess/27`; a model without it keeps its IR bytes and digest, and the JSON Schema of such a struct is `oneOf` the field's schema and the struct's object, closed unless it declares `undeclared_fields: ignored`, annotated `x-ess-shorthand` (beyond10x/ess#594).",
            "A minted value may be required present in an `Optional` field, `{generated: true, present: true}`, wherever `{generated: true}` is admitted: the implementation must supply a value, and the interpreted target and synthesis treat it as present; it is refused over a required target and with `present: false` (`type_mismatch`). A `sets:` entry may store the value this outcome publishes, `{payload: <Event>.<field>}`, naming an event this outcome fills under `payload:` and a field given a source there, at a type assignable to the stored field without a conversion; it is refused in a payload, an error payload and after `else:`. Below `ess/27` both shapes keep the nested-mapping reading they had, and a refusal of that reading names `ess/27` (beyond10x/ess#545).",
            "An actor may declare `system: true`, the system itself; a command granted to at least one actor, every one of them a system actor, is system-issued, and conformance awaits its outcome rather than invoking it. A system-issued command may declare `await_within: PT<seconds>S`, how soon the system takes its step. `system: true` beside `attributes:`, `await_within:` on a command that is not system-issued and a binding invoking a system-issued command are refused (`conflicting_declaration`), and below `ess/27` both keys are refused naming `ess/27` (beyond10x/ess#542).",
            "A value may read the head of an ordered selection, `{related: {entity, where, order_by, first}}`: the first row the selector selects by `order_by: [<field> [desc], …, <identity>]`, the identity last as the tie-break, and no value where it selects none; below `ess/27` the shape is refused naming `ess/27` and keeps no other meaning (beyond10x/ess#543).",
            "A set effect's `instances:` or `affects:` filter may read the candidate row's identity, `<identity> == input.<field>` or, in an `affects:` entry, `<identity> == subject.<field>`, as a row-set selector reads it, while `state` stays unreadable; below `ess/27` the read is refused alone, naming `ess/27`, and a filter not reading the identity keeps its meaning (beyond10x/ess#547).",
            "A selector's `where:` may read a value its own outcome publishes, `payload.<Event>.<field>`, naming an event the outcome fills and a field given a source there, so one selector scopes another's rows; values that read each other are refused, and below `ess/27`, or over an entity declaring a field `payload`, the path keeps the meaning it had (beyond10x/ess#549).",
            "An `affects:` entry over an input list (`each:`) may move or delete the row each element names, `moves: <Entity>.<transition>` or `deletes: <Entity>`, and `each:` may carry a `where:` over the element and the input, so one call takes each named row to its own transition by the answer the input carries for it: the entries apply in the order written, an element its filter does not select, one naming no row and one whose row rests outside the move's `from` states are skipped, and nothing is created; two such entries may move rows of one entity, the `distinct:` requirement is unchanged, and `where:` on the entry beside `each:` stays refused; below `ess/27` the entry's `moves:` or `deletes:` keeps its `conflicting_declaration`, its hint naming `ess/27`, and a `where:` inside `each:` is refused as `unsupported_format_version` naming `ess/27`; an entry without them keeps its IR bytes and digest (beyond10x/ess#596).",
            "The selector of a related read or a head and of a row-set `when_related:` may test each candidate's related rows, `exists: {in: {entity: <Entity>}, as: <name>, that: <predicate>}`, true when some row of the entity bound to `<name>` satisfies the body, a bare name still reading the candidate; the body must tie the rows to the candidate with a top-level `<name>.<field> == <candidate field>` (`missing_declaration`), `forall` over rows is refused with its `not: {exists: …}` rewrite and a rows test inside another as `unsupported_construct`, a binder naming a candidate field, `state` or a root as `conflicting_declaration`, and every other predicate site refuses it as `unsupported_construct`; below `ess/27` it is refused as `unsupported_format_version` naming `ess/27`, where it was a parse refusal at every format (beyond10x/ess#551).",
            "A value may be computed by an expression, `{expr: \"<expression>\"}`, in `sets:`, an event's `payload:` and an error's `payload:`, and a view field may be computed from its source row, `{name: elapsed, type: Duration, expr: \"ended_at - started_at\"}` (G1, `docs/design/generic-language-features.md`): `+ - * /` over Integer and Decimal, exact, `/` an `Optional<Decimal>` at six places half-even and absent at a zero divisor; `round(x, digits, half_even | half_up | down)`, `abs`, `min`, `max`, `coalesce(a, b)`; `Timestamp - Timestamp` a `Duration`, `Timestamp ± Duration`, `Duration ± Duration`, `Duration * Integer`, literals `60s`, `5m`, `1h`; reading `input.<path>` and, on an existing subject, `subject.<field>`, or a view's source fields; typed against the field it fills (`type_mismatch`, an `Optional` result into a required field naming `coalesce`), `now` refused as a value (`unsupported_construct`), a set effect's `sets:` and an aggregate view refused (`unsupported_construct`); below `ess/27` the source keeps its nested-mapping reading and a refusal of it names `ess/27`, and `expr:` on a view field is refused as `unsupported_format_version` naming `ess/27`; the generated Rust and Go behaviours and queries and Entity Runtime keep such a command or view an obligation, named by the expression (beyond10x/ess#560).",
            "A value reads what its branch established: a refusal guarded by a related row the addressed record's stored reference names, `when_related: {via: <field>, …}`, reads that record's stored fields with `{subject: …}` in its error payload; an `Optional` input reads at its present type in a `when_related:` branch over it, `via: input.<field>`, since an absent reference selects no such branch; a stored `Optional` field reads at its present type under its own `when_subject: {predicate: defined(<field>)}`, and `{related: {via, field}}` under `when_related: {predicate: defined(<field>)}`; every other `Optional` read keeps its refusal, and below `ess/27` these keep theirs, the hint naming `ess/27`; the generated Rust and Go behaviours keep a command copying a narrowed value an obligation, named by the read (beyond10x/ess#555, beyond10x/ess#556).",
            "A command outcome's guard (`when:`, `when_subject:`, `when_related:`) may read a fact through a digest or encoding function, written unquoted on the right of a comparison, `challenge != base64url(sha256(ascii(input.verifier)))` (RFC 7636 PKCE `S256`): `sha256(x)` the SHA-256 digest (FIPS 180-4) of a String's UTF-8 bytes or of Bytes, `base64url(x)` Bytes in base64url without padding (RFC 4648 § 5), `ascii(x)` a String's ASCII bytes and unknown for a non-ASCII text, one fact through any chain of them, canonically `{expr: \"<expression>\"}`; a misuse is refused as `type_mismatch` naming the type the function takes, a function elsewhere (an invariant, a view filter, a selector) as `unsupported_construct`, and below `ess/27` the unquoted spelling as `unsupported_format_version` naming `ess/27`, while quoted it stays the text it spells; synthesis arranges the stored value the input it sends computes, and witnesses a held-state refusal on a row and input where one declared after it holds too; the generated Rust and Go behaviours keep such a command an obligation and Entity Runtime refuses the guard as `FunctionCallUnsupported` (beyond10x/ess#584).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 28,
        release: Some("0.64.0"),
        added: &[
            "A value may read the lifecycle state of the row a reference names, `{related: {via, field: state}}`, through a chained `via:` too, typed as that entity's `State` and read as the row's guards read `state`; a refusal's error payload reading the row its `when_related:` guard reads is asserted by the refusal's scenario; below `ess/28` the read is refused as `unsupported_format_version` naming `ess/28` (beyond10x/ess#557).",
            "A view may read the row a reference of its source names, one hop, as that row is when the view is read: a field declaring `field: {related: {via: <reference>, field: <field | state>}}`, typed `Optional` because it is absent where the reference is absent or names no row, and a filter path `<reference>.<field>`, unknown there, so the row is not shown; a reference is a field typed as one entity's identity, or `Optional` of one, by the rule `{related: …}` follows. Navigation in an aggregate view, beside `paging:` or `absent:`, or as an `order_by:` key is refused as `unsupported_construct`, a field read through a reference under the name of a source field as `conflicting_declaration`, and below `ess/28` each is refused as `unsupported_format_version` naming `ess/28`; a model without it keeps its IR bytes. Each such view is witnessed by a `<view>/reference/<field>` scenario (suite/54 and /55) reading it before and after the referenced row changes, and generated Rust and Go keep its query an obligation, named (beyond10x/ess#564).",
            "A branch may require several related rows at once, `when_related: {all: [{via: input.<field>, predicate: …}, …]}`: at least two rows, each named by a distinct input identity, every one present and satisfying its own predicate; it answers among the present related rows' refusals, each row it lists needs its own `exists: false` answer, an element that is not a row an input names with a `predicate:`, a repeated row, a single row and `all:` beside another key are refused, and below `ess/28` the branch is refused as `unsupported_format_version` naming `ess/28`; generated Rust and Go keep the command an obligation and Entity Runtime lowering refuses it, each by name (downstream report 2026-10-19, finding 11).",
            "A `when_related:` guard may read an input typed `List<…>` of one entity's identity, `when_related: {via: input.<list>, exists: false}`: taken when some element names no row of that entity, so an empty list selects no such branch; the branch's error or event payload may read the first element, in list order, that names no row, `{missing: input.<list>}`, typed as the element. A `predicate:` over the rows a list names, a list in `all:`, a stored list field and a list beside another related row are refused by name; below `ess/28` the list guard keeps its `type_mismatch`, its hint naming `ess/28`, and `{missing: …}` is the nested mapping it was. Synthesis sends the refusal a created row then an identity no row carries and asserts the payload names the second, sends the accepting branch two created rows, and every other run an empty list; generated Rust and Go keep the command an obligation and Entity Runtime lowering refuses it, each by name (beyond10x/ess#558).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 29,
        release: Some("0.67.0"),
        added: &[
            "A command outcome's guard (`when:`, `when_subject:`, `when_related:`) may call a function of one fact on the left of a compact comparison, `coalesce(is_error, true) == false` or `coalesce(retries, 0) > 3`, the spelling of the structured `{compare: {left: {expr: \"…\"}, op, right}}`: a guard over an `Optional` fact says what an absent value compares as, and is decided for every record, absent ones included. Text on the left that is no function of exactly one fact is refused as `type_mismatch`, a call on the left outside a command outcome's guards as `unsupported_construct`, and below `ess/29` the spelling is refused as `unsupported_format_version` naming `ess/29`, where it was a parse refusal at every format (beyond10x/ess#620).",
            "An `external:` branch may carry `when_subject: {predicate: …}`, which narrows it to the records the predicate selects: the provider is asked, and the branch taken, only on such a record, and the one precedence rule answers it at the held-state step in declaration order among the branches the stored row selects, before `wrong_state:`. A refusal naming no subject reads the subject its siblings name. `before_row: true` beside it is refused as `conflicting_declaration`, so is the `{field, equals}` shape beside `external:`, and below `ess/29` the pair keeps its `conflicting_declaration`, its hint naming `ess/29` (`docs/design/generic-language-features.md` § G4, beyond10x/ess#554).",
        ],
        stricter: &[
            "A guarded branch declared after a branch a later step of the one precedence rule answers is refused as `conflicting_declaration` wherever one request can satisfy both, for every pair of steps 1 to 5, naming both branches, their steps and the order to declare them in; input guards the finite prover shows disjoint may come in either order, and a marker (`unknown_instance:`, `wrong_state:`, an `exists: false`) declared below a guarded branch is not refused. It replaces the held-state rule (beyond10x/ess#486) and the `before_row:` order rule (beyond10x/ess#534), which hold one pair each and keep holding below `ess/29` (`docs/design/generic-language-features.md` § G4).",
        ],
    },
    FormatHistoryEntry {
        major: 30,
        release: Some("0.68.0"),
        added: &[
            "A command reading the row a stored reference names needs no `exists: false` branch where the specification keeps that row present: every branch writing the field writes nothing, its own value or an input its command refuses first with `exists: false` over the same entity, every branch creating the subject sets it, and no branch deletes a row of the referenced entity. A deleting branch or an unchecked writer keeps the branch required as `non_exhaustive_branches`, its hint naming each; below `ess/30` the branch stays required, its hint naming `ess/30`. Generated Rust and Go read the row such a command names with no answer for a missing one; where a branch deletes it, synthesis witnesses the `exists: false` answer by deleting the row an earlier creation linked, and where none does it reports that answer unreachable, naming the writers (`docs/design/generic-language-features.md` § G2, beyond10x/ess#509).",
            "Where a reading command leaves that branch out, the suite reads the row each arranged reference names again after every accepting branch writing a row of the referencing or the referenced entity, through a view of the referenced entity, and requires it present, so a target that removes it fails; the reads are filed under that branch's `<entity>/invariant/after/<command>/<outcome>` scenario of the referencing entity, joining the declared invariants' reads where that scenario exists, so the suite keeps its major; a specification that leaves no branch out keeps its suite bytes (beyond10x/ess#509).",
            "The `where:` of a row-set guard (`when_related: {entity, where, exists | count | forall}`), of a filtered read (`{related: {entity, where, field}}`) and of an ordered head (`{related: {entity, where, order_by, first}}`) may compare `coalesce(<field>, <literal>)` of a candidate row's field with a literal, `coalesce(enabled, true) == true`: an absent value compares as the default, so the selector says whether a row without the field is selected. A `forall:` body, a set effect's filter and every other call there keep their `unsupported_construct`; below `ess/30` the refusal is unchanged, its hint naming `ess/30`. Generated Rust and Go keep such a command an obligation named by its selector, and Entity Runtime refuses it as every row set (`docs/design/generic-language-features.md` § G1, beyond10x/ess#627).",
            "An authored scenario may state an exact value for a field its outcome marks `{generated: true}`, in an event's payload, an error's fields or a view row over a stored field a branch mints: the value is the scenario's own claim, for a value its earlier steps determine (a revision counting its commits, a cursor after the page it asked for), and the suite checks it exactly, so an implementation minting another value fails the scenario. Synthesis still never pins a minted value; below `ess/30` such an act is refused as `ESS-AUTHOR-042`, its message unchanged and its help naming `ess/30` (`docs/design/authored-generated-values.md`, beyond10x/ess#623).",
            "The `where:` of a set effect's selection, an `affects: [{entity, where, …}]` entry and `instances: {where: …}`, may read the candidate row's lifecycle state as `state`, `state == Pending`, as a row-set guard's `where:` does: the state the row holds before the outcome. A state the entity does not declare is refused as in a row-set guard; below `ess/30` `state` there keeps its `unobservable_fact`, its hint naming `ess/30`. Synthesis arranges a row in another state beside each selected row, so a target ignoring the state conjunct fails (`docs/design/generic-language-features.md` § G2, beyond10x/ess#564).",
            "An `external:` race narrowed by `when_subject: {predicate: …}` may declare `compensates: true`: declared above a held-state branch, it answers where the predicate selects the row and the provider takes it, and its refusal moves or updates that row. Synthesis forces the provider on such a row and reads the row back in the compensating state. Below `ess/30` the pair keeps its `refusal_mutated_state`, its hint naming `ess/30` (`docs/design/generic-language-features.md` § G4, beyond10x/ess#623).",
            "A view's `filter:` may order a `Timestamp` field against `now`, `expires_at > now`, where `now` is the instant the view is read. Synthesis writes each row at a `now_offset` instant and claims a row on a side of the bound only when it stays there from 500 ms before its write to 3600 s after it, so no suite format moves. `==` and `!=` against `now`, a window over it and `now` in a view field stay refused; below `ess/30` the ordering keeps its refusal, its hint naming the `from`/`to` parameter idiom and `ess/30`. Generated Rust and Go view queries and Entity Runtime refuse such a filter by name (`docs/design/current-time-guards.md`, beyond10x/ess#560).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 31,
        release: Some("0.69.0"),
        added: &[
            "A `sets:` entry may store the empty list in a required `List<…>` field, `tags: []`, so a creator fills a list it has no input for and a view publishing the field reads it. Only the empty list: a list holding anything keeps its refusal, `[]` over a field that is no `List<…>` (an `Optional<List<…>>` included) is refused as `type_mismatch`, and in an event's or an error's `payload:` and inside a nested mapping it is refused as a `sets:` source only. Below `ess/31` it is refused as `unsupported_format_version` naming `ess/31`; a model without it keeps its IR bytes. The interpreted target stores the empty list, and generated Rust and Go store `Vec::new()` and an empty slice (an adopter report, 2026-10-22).",
            "An input whose type is a `List<…>`, through any newtype or `Optional`, may carry an `example:`, a list each of whose elements is a value of the element type, held as a precondition's literal is: a scalar as a scalar input's example, a struct naming its required members, a list or a map of them. An element its type refuses is refused as `type_mismatch` naming its position, one breaking an invariant of its type as `conflicting_declaration`, as a scalar example is, and a struct element missing a required member as `missing_declaration`; `null` and a `Map<…>` example stay refused. Synthesis sends the example at the plain instance wherever no guard reads into the list, as it sends a scalar input's; a list without one is sent as before. Below `ess/31` a list example keeps its `type_mismatch`, its hint naming `ess/31`; a model without one keeps its IR bytes (an adopter report, 2026-10-22).",
            "A `sets:` entry over a `List<T>` or `Optional<List<T>>` field of an existing subject may append one input element, `items: {append: input.item}`: the stored value is the list the row held before the outcome, absent read as empty, with the element last. The element is `input.<path>` of type `T` exactly; another type, an `Optional` read included, is refused as `type_mismatch` naming both, as is a target that is no list and an element that is no `input.<path>`. On `creates:` and in an event's or an error's `payload:` it is refused as `conflicting_declaration`, inside a nested mapping as `type_mismatch`, and on a set effect as `unsupported_construct`. Below `ess/31` the mapping is the nested one it always was, and over a `List<…>` field it is refused as `unsupported_format_version` naming `ess/31`; a model without it keeps its IR bytes. The interpreted target and generated Rust and Go append to the previous list (an adopter report, 2026-10-22).",
            "A field's `presence:` may be `omitted_or_null`, wherever `presence:` is taken (struct, entity, command input and response, event and error fields): the member may be left out or sent as `null`, and both read as one absent value. The property is projected as `null_when_absent`'s `anyOf [T, null]` and is not required; a conformance suite never carries the value, so both spellings are admitted and the suite keeps the bytes of a field without a policy. On a field that is no `Optional<…>` it is refused as `type_mismatch`; below `ess/31` it is refused as `unsupported_format_version` naming `ess/31` (`docs/design/omitted-or-null-presence.md`, part of beyond10x/ess#678).",
            "A view field written field by field over a field of its source entity carries that field's `presence:` when it is `Optional`, in a view without `shape:` or aggregation, unless it is computed or read through a reference: its row schema and suite follow the policy, and the interpreted target leaves an absent member out under `omitted_when_absent`. Below `ess/31` a view field carries none; a model whose views project no field with a policy keeps its IR bytes (`docs/design/omitted-or-null-presence.md` § 2, beyond10x/ess#677).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 32,
        release: Some("0.70.0"),
        added: &[
            "A command may guard on rows its input names, `when_related: {via: input.<field>, exists: false}` or `{via: input.<field>, predicate: …}`, beside a row-set guard, `when_related: {entity, where, exists | count | forall}`: the one precedence rule answers a missing named row first, in declaration order, then every refusal over a present named row or a row set in declaration order, then the accepting branches. A `when_subject` guard beside a row set keeps its `unsupported_construct`, and below `ess/32` so does the pair, its message unchanged and its hint naming `ess/32`. Synthesis witnesses each branch it can arrange on rows the declared commands create and names the branch it cannot, as `ESS-SYNTH-001` does; generated Rust and Go keep the command an obligation, and Entity Runtime lowering refuses it by name (`docs/design/generic-language-features.md` § G4, beyond10x/ess#554).",
            "A struct may declare `fields: []`, open or closed: open (`undeclared_fields: ignored`), every object is a value and it projects as an object admitting any member; closed, `{}` is its only value. Generated Rust, Go and TypeScript decode it as such. Below `ess/32` an empty struct keeps `empty_declaration` (`ESS-TYPE-007`), its message unchanged and its hint naming `ess/32`; an enum or a union with no variants keeps it at every format (beyond10x/ess#649).",
            "A lifecycle state may declare its wire spelling, `states: [{name: Indexing, wire: indexing}, Ready]`. The spelling is the wire value of the state's variant of `<Entity>.State`, so JSON Schema, OpenAPI, AsyncAPI and generated Rust, Go and TypeScript spell the state `indexing` and refuse `Indexing`; guards, transitions, `moves:` and conformance suites keep the declared name, and the adapter spells the wire. Two states of one lifecycle spelled alike are refused as `conflicting_declaration`. Below `ess/32` the mapping is refused as `unsupported_format_version` naming `ess/32`, at the state; a lifecycle that spells no state keeps its IR bytes. `ess verify diff` reports a changed spelling as the state enum's `variant_wire_name_changed`, and Entity Runtime lowering refuses a spelled state by name (beyond10x/ess#639).",
        ],
        stricter: &[
            "Two variants of one enum spelled alike on the wire, by name or by declared `wire:`, are refused as `conflicting_declaration`; below `ess/32` such an enum keeps validating (beyond10x/ess#639).",
        ],
    },
    FormatHistoryEntry {
        major: 33,
        release: Some("0.78.0"),
        added: &[
            "An input whose type is a struct (open or closed), a `Map<…>` or `Json`, through any newtype or `Optional`, may carry an `example:`, held as a precondition's literal is: a struct names every required member, each of its type and true of the struct's invariants, a map names keys of its key type and values of its value type, and a `Json` example is any value but `null`. An open struct (`undeclared_fields: ignored`) admits members it does not declare and keeps them as written, as list example elements and precondition literals of one now do; a closed struct refuses them as `undeclared_reference`. A union example stays refused. Synthesis sends the example at the plain instance: a map or `Json` example as written, a struct example through its declared members, so a guard reading one keeps the scenario that refutes it, with undeclared members carried as written and an `Optional` member the example leaves out left out. Below `ess/33` each keeps its refusal, its hint naming `ess/33`; a model without such an example keeps its IR bytes (a downstream report, 2026-10-30).",
            "A lifecycle transition may carry a one-line `summary:`, `{name: release, from: [Held], to: Open, summary: …}`, and a lifecycle state may carry one in its mapping form, `{name: Held, summary: …}`, with or without `wire:`. A state's summary is the summary of its variant of `<Entity>.State`; guards, transitions, `moves:` and conformance suites keep naming states and moves by name, and a summary-only state is not refused as a wire spelling. One state declared twice with two summaries is refused as `conflicting_declaration`. Below `ess/33` either is refused as `unsupported_format_version` naming `ess/33`, at the state or the transition; a lifecycle without one keeps its IR bytes. `ess verify diff` reports a moved state summary as the state enum's `variant-summary-changed` and a moved transition summary as `transition-summary-changed`, compatible (a downstream report, 2026-10-30).",
            "An entity may declare `provided: true`: the deployment holds its rows, and no command of the specification need create one. Where synthesis needs a row of it that no declared outcome creates, the row a `when_related: {via: input.<field>}` guard reads, the scenario resolves an entity fixture `{name, type, entity, state}` before execution and sends its identity, and the `exists: false` branch is sent a fresh identity; such a suite is `ess-conformance/60` or `/61`. The interpreted target creates the row in the named state, and the generated Go and TypeScript runtimes pass the entity and the state to their provider. A subject, an owner or a view's population that needs a provided row nothing creates is refused by name, and so is a guard over a provided row's fields. Below `ess/33` the key is refused as `unsupported_format_version` naming `ess/33`; a model without it keeps its IR bytes (a downstream report, 2026-10-30).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 34,
        release: Some("0.85.0"),
        added: &[
            "A compensating refusal (`compensates: true` beside `external:`) may delete the row its `instance:` names, `deletes:` as an accepting branch spells it: the interpreted target removes the row and answers the error, and its scenario forces the branch, requires the error and no event, and requires the row absent from every immediate view of the entity. `creates:`, `affects:` and `emits:` beside the marker stay refused. Below `ess/34` the delete is refused as `refusal_mutated_state` naming `ess/34` (beyond10x/ess#585).",
        ],
        stricter: &[
            "A named refusal decided by input (`when:`) or by a related row (`when_related:`) that names no subject of its own, on a command whose other branches address an existing row through the input, observes that row completely and requires it unchanged, as a held-state, `when_subject:` or `external:` refusal does; below `ess/34` its suite keeps its bytes (beyond10x/ess#587).",
        ],
    },
    FormatHistoryEntry {
        major: 35,
        release: Some("0.89.0"),
        added: &[
            "An `affects:` entry over an input list may take a list naming one row more than once, `each: {in: input.<list>, as: <name>, repeated: last_wins}`: its elements apply one after another in list order, each to the row as the elements before it left it, and the entry needs no declared `distinct:` holding the identity member distinct. An upsert repeat writes over what an earlier element wrote, so the last element's values stay; a move repeat takes the transition only from a state in its `from` and is otherwise skipped; a delete repeat names no row and is skipped; and `where:` inside `each:` selects the elements first. `last_wins` is the only value; another is refused by name. List order holds inside one entry, so the key is refused as `conflicting_declaration` where another `each:` entry of the outcome writes the same entity. Below `ess/35` the key is refused as `unsupported_format_version` naming `ess/35`; an entry without it keeps its `distinct:` requirement and its IR bytes. The interpreted target applies the list in order and synthesis sends a list naming the held row twice, reading back the last element's values; generated Rust and Go keep the command an obligation naming the key, Entity Runtime lowering refuses it by name, and `ess verify diff` reports declaring it as widening and dropping it as narrowing (beyond10x/ess#748).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 36,
        release: Some("0.91.1"),
        added: &[
            "An aggregate measure may compute an expression of its source row, `{avg: {expr: \"ended_at - started_at\"}}`, `{sum: {expr: \"duration_s * level.weight\"}}`: the expression reads the row's observable fields and an attribute of an enum field (`<field>.<attribute>`), typed by the expression language, and the measure is over its value per row. `count_distinct` admits an Integer, Decimal, String, Boolean or Timestamp value; `sum` an Integer, Decimal or Duration, whose result is that type; `avg` an Integer, Decimal or Duration, whose result is `Optional<Decimal>`, a Duration's mean in seconds; `min`/`max` an Integer, Decimal, String, Timestamp or Duration, whose result is `Optional` of it. A value that may be absent, an `Optional` read or a quotient, needs `skip_absent: true`, and `skip_absent` over a value always present is refused as `conflicting_declaration`; a read of a field the source does not declare, of an attribute its enum does not declare, or of `now` is refused by name. The bare `{sum: field}` keeps its meaning and its IR bytes. The interpreted target and synthesis compute the expected figure per row with the shared evaluator; generated Rust and Go view queries keep such a view an obligation naming the expression (`docs/design/generic-language-features.md` § G3, beyond10x/ess#561).",
            "An enum may declare `ordered: true`: its declaration order is the order of its values, so `min` and `max` over a field of it read the variant declared last as the greatest. `min`/`max` over an enum without it are refused as `type_mismatch`, naming the flag, and over a `Duration` field they compare elapsed seconds, as do `sum` and `avg`. `ess verify diff` reports a flipped flag as the enum's `ordered-changed`. Below `ess/36` the key, an expression measure and a Duration measure are refused as `unsupported_format_version` naming `ess/36`; an enum without the key keeps its IR bytes (beyond10x/ess#566).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 37,
        release: Some("0.93.0"),
        added: &[
            "The next format, open with no construct of its own: a specification declaring it reads and compiles exactly as at the format before it, and the constructs of one release are added to it, each refused as `unsupported_format_version` naming `ess/37` below it.",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 38,
        release: Some("0.99.18"),
        added: &[
            "A `when_related:` guard may name the row it reads through a member of a struct input, `via: input.settings.primary` with `exists: false` or `predicate:`, as an `all:` element, and a `List<…>` member of references, `via: input.settings.depots, exists: false`, with its `{missing: input.settings.depots}`, the `input.<path>` `sets:` reads: a member the struct does not declare is refused as `undeclared_reference` naming its members, a member that is no entity identity or a path crossing a list, a map or a union as `type_mismatch` naming the type, and a route through an `Optional` reads as an Optional reference, checked only when present. Below `ess/38` each is refused as `unsupported_format_version` naming `ess/38`, and a struct value written `{missing: input.a.b}` keeps its reading as that struct value; a model without a path there keeps its IR bytes (beyond10x/ess#640).",
            "`instance:` on an `updates:`, `moves:` or `deletes:` branch, and the `unknown_instance:` and `existing_instance:` branches answering it, may name a member of a struct input, `instance: target.parcel_id`, and an `affects:` entry may walk a `List` member, `each: {in: input.batch.lines, as: line}`: a member the struct does not declare is refused as `undeclared_reference`, a member of the wrong type and a path crossing a list, a map or a union as `type_mismatch`, and an `instance:` reached through an `Optional` as an `Optional` input is; a `distinct:` over the member list holds it distinct. Below `ess/38` each is refused as `unsupported_format_version` naming `ess/38`; a model without such a path keeps its IR bytes (beyond10x/ess#640).",
            "A component may declare `steps:`, the work it starts itself: `{form: level, view, command, actor, every}` runs the command once per row the view answers, each input read from the row field of its name, and `{form: time, command, actor, every}` runs it every period (`PT<seconds>S`). `actor` is optional, the one system actor of a system-issued command when unnamed. An undeclared view, command or actor is `undeclared_reference`, an actor whose grant does not name the command or the view `conflicting_declaration`, a missing `view`, `every`, actor or row field `missing_declaration`, and a row field of another type `type_mismatch`. Below `ess/38` `steps` is refused as `unsupported_format_version` naming `ess/38`; a model without steps keeps its IR bytes.",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 39,
        release: Some("0.99.25"),
        added: &[
            "Every guard that reads rows reads the caller as `when_subject:` does: a `when_related:` predicate, each element of its `all:`, a row set's `where:` and `forall:`, and the `where:` of an `instances:` or `affects:` set effect compare `caller.<attribute>` with `==` or `!=` against a field, `when_related: {via: input.parent_id, predicate: account_id != caller.account_id}`. An attribute that an actor whose `may` names the command does not declare is refused as `conflicting_declaration`, or `undeclared_reference` where no such actor declares it, the hint naming the actor; an ordering or a literal against it is `unobservable_fact`. A refusal guarded so is decided by the caller and answered `403`. A view's `filter:` compares `caller.<attribute>` the same way, alone or under `all:` and `any:`, `filter: account_id == caller.account_id`: every actor whose `may` names the view declares the attribute, a view no actor may read is refused as `undeclared_reference`, and its route takes no parameter for the attribute. Below `ess/39` each is refused as `unsupported_format_version` naming `ess/39`; a model without such a read keeps its IR bytes (beyond10x/ess#636).",
        ],
        stricter: &[],
    },
    FormatHistoryEntry {
        major: 40,
        release: Some("0.99.26"),
        added: &[
            "An expression may read one part of a text cut at a separator, `split_part(<text>, \"<separator>\", <position>)`, wherever a function of a fact is admitted: a command outcome's guards, `when_related: {via: input.plan_id, predicate: split_part(input.unit_id, \":\", 1) != plan_id}`, and an `{expr: …}` value. The text is a `String` or a newtype of one; the separator a quoted text of at least one character; the position a whole number counted from `1` at the front and from `-1` at the back, never `0`. The parts are cut left to right without overlap, adjacent separators leave an empty part, and a text without the separator is its own only part. Positions `1` and `-1` give a `String`; any other an `Optional<String>`, absent past the parts. An empty or computed separator, a computed position, position `0` and a text of another type are refused by name. Below `ess/40` the call is refused as `unsupported_format_version` naming `ess/40`; a model without it keeps its IR bytes.",
        ],
        stricter: &[
            "In a `when_related:` predicate a word that spells the related row's identity or an input field, which are no stored field of the row and which the predicate read as the text the word spells, is refused as `type_mismatch` on the right of a comparison and as the operand of a text operator, naming the spelling that reads it, `input.<field>`, as a word spelling a stored field is; below `ess/40` it keeps its reading as text.",
        ],
    },
];

// `FORMAT_HISTORY` and `SUPPORTED_FORMATS` name the same majors in the same order, and every row
// says what it added; otherwise the build fails here.
const _: () = {
    assert!(
        FORMAT_HISTORY.len() == SUPPORTED_FORMATS.len(),
        "FORMAT_HISTORY needs one row per SUPPORTED_FORMATS major"
    );
    let mut index = 0;
    while index < FORMAT_HISTORY.len() {
        assert!(
            FORMAT_HISTORY[index].major == SUPPORTED_FORMATS[index],
            "FORMAT_HISTORY rows follow SUPPORTED_FORMATS in order"
        );
        assert!(
            !FORMAT_HISTORY[index].added.is_empty(),
            "every FORMAT_HISTORY row says what it added"
        );
        index += 1;
    }
};

/// `true` when this build implements `format`.
pub fn is_supported_format(format: FormatVersion) -> bool {
    SUPPORTED_FORMATS.contains(&format.major())
}

/// The version of the specification language a document is written in — `ess/1`.
///
/// Only the major part exists, and an unknown one is refused rather than interpreted. A document
/// written against `ess/2` may use the same words for different things, and a reader that guesses
/// produces a specification nobody wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(into = "String")]
pub struct FormatVersion(u32);

impl FormatVersion {
    /// The first, and so far only, format.
    pub const V1: Self = Self(1);
    /// Finite Binary64 model primitives, retaining the first format's other semantics.
    pub const V2: Self = Self(2);
    /// Bounded, typed event accessors in binding mappings.
    pub const V3: Self = Self(3);
    /// Declared error wire names, typed command responses and complete emitted payloads.
    pub const V4: Self = Self(4);
    /// Declared enum variant wire names.
    pub const V5: Self = Self(5);
    /// Input eligibility on externally decided outcomes.
    pub const V6: Self = Self(6);
    /// Retained command results and effect-free finite state refusals.
    pub const V7: Self = Self(7);
    /// String predicate operators: `starts_with`, `ends_with` and `contains`.
    pub const V8: Self = Self(8);
    /// Predicates over the existing subject's declared stored fields (`when_subject: {predicate}`).
    pub const V9: Self = Self(9);
    /// Aggregate views: `group_by:` and a field-level `aggregate:`.
    pub const V10: Self = Self(10);
    /// Declared `String` alphabets, input examples and `.count` on text.
    pub const V11: Self = Self(11);
    /// Outcome groups: one outcome declared once for many commands.
    pub const V12: Self = Self(12);
    /// Typed conformance inputs resolved from independently provisioned fixtures.
    pub const V13: Self = Self(13);
    /// Value expressions: `{subject}`, `{increment}`, `{input, else}`, nested struct sources,
    /// `input.` operands in subject predicates and case-insensitive text operators.
    pub const V14: Self = Self(14);
    /// Outcome shapes, subject guards over input, case-insensitive text, new value types and
    /// aggregates over optional fields (retrofit wave 2, beyond10x/ess#138-#157).
    pub const V15: Self = Self(15);
    /// Constructs of the retrofit findings round 3 (beyond10x/ess#162-#179): value sources,
    /// guard operands, outcome selection and paging collected for one release.
    pub const V16: Self = Self(16);
    /// Outcomes whose observable result is the command's typed direct return.
    pub const V17: Self = Self(17);
    /// Constructs of the 0.41 defect round (beyond10x/ess#195, #201, #204, #211), collected for
    /// one release.
    pub const V18: Self = Self(18);
    /// Constructs of the 0.46 generated-behaviour round: `payload:` sources for the fields of the
    /// error an outcome reports (`story:error-payload-sources`).
    pub const V19: Self = Self(19);
    /// Constructs of the downstream-gaps round: `state`, the related row's held lifecycle state, in
    /// a `when_related` predicate (beyond10x/ess#229).
    pub const V20: Self = Self(20);
    /// Outcome-scoped one-time response disclosure authority.
    pub const V21: Self = Self(21);
    /// Present-related predicate refusals compose after a held-row `wrong_state` refusal; a union
    /// variant may carry no payload (beyond10x/ess#418).
    pub const V22: Self = Self(22);
    /// An `updates:` whose `sets:` writes the identity re-keys the record (beyond10x/ess#429); the
    /// held lifecycle state as a value source, `{subject: state}` (beyond10x/ess#458).
    pub const V23: Self = Self(23);
    /// A struct type or a command's response that ignores the fields it does not declare,
    /// `undeclared_fields: ignored` (beyond10x/ess#500).
    pub const V24: Self = Self(24);
    /// A create-or-update command selects among its update branches by the stored row's fields,
    /// `when_subject:` beside a creating `unknown_instance:` branch (beyond10x/ess#530).
    pub const V25: Self = Self(25);
    /// A named refusal that addresses an existing row is witnessed on the whole row: an `external:`
    /// refusal's scenario reads the row back and requires it unchanged (beyond10x/ess#587).
    pub const V26: Self = Self(26);
    /// One precedence rule decides which guard answers first
    /// (`docs/design/generic-language-features.md` § G4, beyond10x/ess#554); a binding condition
    /// and a binding selection compare a Boolean leaf with `true` or `false`, and a command
    /// guarding on a related row may answer an unknown addressed identity with an
    /// `unknown_instance:` branch, at step 2 of that rule (downstream report, 2026-10-18); a minted value stored present and a `sets:` value read from the outcome's own
    /// payload (beyond10x/ess#545), system actors and the await bound (beyond10x/ess#542), the head of an
    /// ordered selection (beyond10x/ess#543), set-effect filters reading the row's identity
    /// (beyond10x/ess#547), a selector reading a published value (beyond10x/ess#549), a struct's
    /// shorthand field, a value written as that field alone (beyond10x/ess#594), and a selector
    /// testing each candidate's related rows (beyond10x/ess#551).
    pub const V27: Self = Self(27);
    /// Queries over rows, the rest of the first cut after `ess/27` shipped
    /// (`docs/design/generic-language-features.md` § G2): a related row's lifecycle state as a
    /// value (beyond10x/ess#557), a view reading the row a reference of its source names
    /// (beyond10x/ess#564), several related rows required in one branch, and a guard over the
    /// rows a list of references names (beyond10x/ess#558).
    pub const V28: Self = Self(28);
    /// The rest of the typed expression language after `ess/28` shipped
    /// (`docs/design/generic-language-features.md` § G1): a function of one fact on the left of a
    /// compact comparison, so a guard says what an absent `Optional` compares as
    /// (beyond10x/ess#620); an `external:` branch narrowed to the records a subject guard selects
    /// (`docs/design/generic-language-features.md` § G4, beyond10x/ess#554).
    pub const V29: Self = Self(29);
    /// Enforced references (`docs/design/generic-language-features.md` § G2): a command
    /// reading the row a stored reference names needs no `exists: false` branch where the
    /// specification keeps that row present (beyond10x/ess#509).
    pub const V30: Self = Self(30);
    /// The empty list as a `sets:` source, `tags: []`, over a required `List<…>` field, and an
    /// `example:` on an input of `List` type (adopter reports, 2026-10-22).
    pub const V31: Self = Self(31);
    /// A row set beside rows the input names (`docs/design/generic-language-features.md` § G4):
    /// a command may guard on both, answered by the one precedence rule (beyond10x/ess#554); a
    /// struct declaring no fields (beyond10x/ess#649); a lifecycle state's wire spelling, and no
    /// two enum variants spelled alike (beyond10x/ess#639).
    pub const V32: Self = Self(32);
    /// Structured input examples, rows a deployment provides, and lifecycle member summaries
    /// (wave D325, downstream reports of 2026-10-30).
    pub const V33: Self = Self(33);
    /// A compensating refusal that deletes its addressed row, and the complete read-back of every
    /// named refusal of a command addressing an existing row
    /// (`story:every-witness-reads-back-its-outcome-effect`, beyond10x/ess#585, #587).
    pub const V34: Self = Self(34);
    /// An `each:` entry taking a list that names one row more than once, its elements applied in
    /// list order, `repeated: last_wins`
    /// (`story:an-each-write-may-take-repeated-identities-in-list-order`, beyond10x/ess#748).
    pub const V35: Self = Self(35);
    /// Aggregates over expressions (`docs/design/generic-language-features.md` § G3): a measure
    /// computes an expression of the source row, and `min`/`max` admit every ordered type, an enum
    /// declaring `ordered: true` included (`story:aggregate-measures-over-expressions`,
    /// beyond10x/ess#561, #566).
    pub const V36: Self = Self(36);
    /// Addressing through a member of a struct input: `via:`, `all:` elements, `instance:`,
    /// `each: {in:}` and `{missing:}` read the `input.<path>` `sets:` reads
    /// (`story:via-and-instance-may-name-a-member-of-a-struct-input`, beyond10x/ess#640); `ess/37`,
    /// released in 0.93.0 with no construct, keeps its meaning.
    pub const V38: Self = Self(38);
    /// The caller in every guard that reads rows: a `when_related:` predicate, its `all:`
    /// elements, a row set's `where:` and `forall:`, and a set effect's `where:` compare
    /// `caller.<attribute>` with a field, as `when_subject:` does from `ess/16`
    /// (`story:caller-attributes-are-readable-in-a-when-related-predicate`, beyond10x/ess#636).
    pub const V39: Self = Self(39);
    /// One part of a text cut at a separator, `split_part(<text>, "<separator>", <position>)`,
    /// wherever a function of a fact is admitted (`docs/design/text-split-part.md`,
    /// `story:a-text-is-split-at-a-separator-and-its-parts-are-read`).
    pub const V40: Self = Self(40);

    /// How a format version is written.
    pub const PREFIX: &'static str = "ess/";

    /// The pattern published in generated JSON Schema.
    pub const PATTERN: &'static str = "^ess/[1-9][0-9]*$";

    /// Builds a format version. Zero is rejected: it invites "unversioned".
    pub fn new(major: u32) -> Result<Self, ParseError> {
        if major == 0 {
            return Err(ParseError::reference(
                "specification format",
                "ess/0",
                "format versions start at 1",
            ));
        }
        Ok(Self(major))
    }

    /// The numeric part.
    pub const fn major(self) -> u32 {
        self.0
    }

    /// The repair of a refusal that needs this format, ``write `format: ess/N` on the source
    /// that declares the system``.
    ///
    /// The `format:` key belongs to the one source that carries `system:`. A hint that names
    /// only the version sends a writer to the file the diagnostic points at, which is the
    /// construct's file and not the system's
    /// (`story:every-format-version-hint-names-the-source-that-declares-the-system`). Every
    /// hint that asks for a specification format is built here, or with
    /// [`crate::declaration_hint!`] where a `&'static str` is needed;
    /// `tests/format_hint_source_scan.rs` refuses any other literal that spells one.
    #[must_use]
    pub fn declaration_hint(self) -> String {
        format!("write `format: {self}` on the source that declares the system")
    }

    /// `true` when this build implements it.
    pub fn is_supported(self) -> bool {
        is_supported_format(self)
    }

    /// The format that introduced `function`, where a format after the one that introduced
    /// function calls did: `split_part` from `ess/40` (`docs/design/text-split-part.md`). `None`
    /// for the functions of `ess/27`, which the gate of calls itself holds.
    pub fn of_function(function: ess_primitives::expr::Function) -> Option<Self> {
        use ess_primitives::expr::Function;
        match function {
            Function::SplitPart => Some(Self::V40),
            Function::Abs
            | Function::Min
            | Function::Max
            | Function::Coalesce
            | Function::Sha256
            | Function::Base64Url
            | Function::Ascii => None,
        }
    }

    /// The first function `expr` calls, in the order written, that a format after `self`
    /// introduced, with that format ([`Self::of_function`]); `None` where `self` admits every one.
    pub fn function_below(
        self,
        expr: &ess_primitives::expr::Expr,
    ) -> Option<(ess_primitives::expr::Function, Self)> {
        expr.functions().into_iter().find_map(|function| {
            Self::of_function(function)
                .filter(|since| self.major() < since.major())
                .map(|since| (function, since))
        })
    }

    /// Parses `ess/1`.
    ///
    /// The shape is checked here; whether the version is one this build implements is a validation
    /// question, so that a document from the future is refused with a code and a location rather
    /// than with a parse error nobody can match on.
    pub fn parse(value: &str) -> Result<Self, ParseError> {
        let digits = value.strip_prefix(Self::PREFIX).ok_or_else(|| {
            ParseError::reference(
                "specification format",
                value,
                "a format is written `ess/1`; this is not an ESS document",
            )
        })?;
        // `u32::from_str` would accept `ess/01` and `ess/+1`, which the published pattern
        // `^ess/[1-9][0-9]*$` rejects — a parser looser than its own schema means a document the
        // editor calls invalid and the tool accepts.
        let major = crate::name::parse_major(digits).ok_or_else(|| {
            ParseError::reference(
                "specification format",
                value,
                "expected a whole number after `ess/`, without a leading zero",
            )
        })?;
        Self::new(major)
    }
}

impl fmt::Display for FormatVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", Self::PREFIX, self.0)
    }
}

/// [`crate::system::FormatVersion::declaration_hint`] for a format written as a literal, as a
/// `&'static str`, for a hint that must be a constant: `declaration_hint!(31)` is
/// ``"write `format: ess/31` on the source that declares the system"``.
#[macro_export]
macro_rules! declaration_hint {
    ($major:literal) => {
        concat!(
            "write `format: ess/",
            $major,
            "` on the source that declares the system"
        )
    };
}

impl FromStr for FormatVersion {
    type Err = ParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<FormatVersion> for String {
    fn from(value: FormatVersion) -> Self {
        value.to_string()
    }
}

impl<'de> serde::Deserialize<'de> for FormatVersion {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

impl schemars::JsonSchema for FormatVersion {
    fn schema_name() -> String {
        "FormatVersion".to_owned()
    }

    fn json_schema(_: &mut schemars::gen::SchemaGenerator) -> schemars::schema::Schema {
        let mut schema = schemars::schema::SchemaObject {
            instance_type: Some(schemars::schema::InstanceType::String.into()),
            ..Default::default()
        };
        schema.string().pattern = Some(Self::PATTERN.to_owned());
        schema.metadata().description =
            Some("The specification language version, such as `ess/1`.".to_owned());
        schema.into()
    }
}

/// Where one part of a specification came from.
///
/// A label, not a handle: this crate never opens it. `system.yaml`, `domains/invoice.yaml`, or
/// `<document>` for a specification that arrived as one string. Its only job is to make a
/// cross-file conflict nameable — "declared in both of these" is a fixable diagnostic, "declared
/// twice" is not.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(transparent)]
pub struct Source(String);

impl Source {
    /// The label for a specification that arrived as a single document.
    pub const DOCUMENT: &'static str = "<document>";

    /// Labels a part.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The label for a single-document specification.
    pub fn document() -> Self {
        Self::new(Self::DOCUMENT)
    }

    /// The label itself.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for Source {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for Source {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

/// The system-level declarations, which exactly one source carries.
///
/// Kept apart from [`SpecPart`] because a `domains/invoice.yaml` has none of them: it contributes
/// domains to a system it does not name.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SpecHeader {
    /// The system's namespace — `billing`.
    pub name: QualifiedName,
    /// The system's own version — `billing/v3`.
    pub version: Version,
    /// The specification language the document is written in.
    pub format: FormatVersion,
    /// What the system is called on the wire, and what a person is shown.
    pub naming: Naming,
    /// What the system is, in one paragraph.
    pub summary: Option<String>,
    /// The ambient command invocations every scenario and every explored sequence runs inside,
    /// in order (ess/15).
    pub preconditions: Vec<Precondition>,
}

/// One ambient command invocation a system runs inside — an open session whose user row exists
/// (ess/15, beyond10x/ess#152, `docs/design/outcome-shapes.md`).
///
/// Synthesis runs the list, in order, before every scenario's arrangement, and a generated explorer
/// runs it before every sequence, so the model it compares against starts from the state the
/// preconditions leave. Each must take the command's declared success branch; one that is refused
/// fails the scenario as setup. An input value a deterministic generator cannot choose comes from
/// the command's `fixture_inputs:` (ess/13), written `{fixture: name}` or left out.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct Precondition {
    /// The command invoked.
    pub command: QualifiedName,
    /// The actor it is invoked as; omitted, the actor the specification grants it to.
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    pub actor: Option<QualifiedName>,
    /// Its input by declared field: a literal, or `{fixture: name}`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub input: BTreeMap<String, ess_primitives::node::Node>,
}

/// One source's contribution to a specification.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SpecPart {
    /// Where it came from.
    pub source: Source,
    /// The system-level declarations, when this is the source that carries them.
    pub header: Option<SpecHeader>,
    /// The domains it declares. Several sources may contribute to one domain.
    pub domains: Vec<DomainSpec>,
    /// Types that belong to the system rather than to any one domain.
    pub types: Vec<NamedType>,
}

impl SpecPart {
    /// An empty contribution from `source`.
    pub fn new(source: impl Into<Source>) -> Self {
        Self {
            source: source.into(),
            header: None,
            domains: Vec::new(),
            types: Vec::new(),
        }
    }

    /// Makes this the source that declares the system.
    #[must_use]
    pub fn with_header(mut self, header: SpecHeader) -> Self {
        self.header = Some(header);
        self
    }

    /// Adds a domain.
    #[must_use]
    pub fn with_domain(mut self, domain: DomainSpec) -> Self {
        self.domains.push(domain);
        self
    }

    /// Adds a system-level type.
    #[must_use]
    pub fn with_type(mut self, declared: NamedType) -> Self {
        self.types.push(declared);
        self
    }
}

/// Every source that makes up one specification.
///
/// The manifest is what a directory of `.yaml` files becomes once something has read them. It has
/// no opinion about where they were: the compiler crate produces one from a directory, a test
/// produces one from string literals, and both compile the same way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    parts: Vec<SpecPart>,
}

impl Manifest {
    /// An empty manifest.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a part.
    pub fn push(&mut self, part: SpecPart) {
        self.parts.push(part);
    }

    /// Adds a part, for builder-style assembly.
    #[must_use]
    pub fn with(mut self, part: SpecPart) -> Self {
        self.push(part);
        self
    }

    /// Every source in the manifest, in the order it was added.
    pub fn sources(&self) -> impl Iterator<Item = &Source> + '_ {
        self.parts.iter().map(|part| &part.source)
    }

    /// The parts.
    pub fn parts(&self) -> &[SpecPart] {
        &self.parts
    }

    /// How many sources contribute.
    pub fn len(&self) -> usize {
        self.parts.len()
    }

    /// `true` when nothing contributes.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// Compiles every part into one specification.
    pub fn compile(self) -> Result<SystemSpec, ValidationErrors> {
        SystemSpec::merge(self.parts)
    }
}

impl FromIterator<SpecPart> for Manifest {
    fn from_iter<I: IntoIterator<Item = SpecPart>>(parts: I) -> Self {
        Self {
            parts: parts.into_iter().collect(),
        }
    }
}

/// A whole specification: one system, its domains, and every type in it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SystemSpec {
    /// The system's namespace — `billing`. Every domain sits inside it.
    pub name: QualifiedName,
    /// The system's own version — `billing/v3` (design §23).
    pub version: Version,
    /// The specification language it is written in. Always one this build implements: an unknown
    /// format is refused during validation, so a validated specification cannot carry one.
    pub format: FormatVersion,
    /// Its bounded contexts, in declaration order.
    pub domains: Vec<DomainSpec>,
    /// Every type in the system, from every domain, indexed by name.
    ///
    /// Domains keep their own declarations; this registry is the index that lets a reference in one
    /// domain resolve against a type declared in another without knowing where it lives.
    pub types: TypeRegistry,
    /// What the system is called on the wire, and what a person is shown.
    pub naming: Naming,
    /// What the system is, in one paragraph.
    pub summary: Option<String>,
    /// The ambient command invocations every scenario runs inside, in order (ess/15).
    pub preconditions: Vec<Precondition>,
}

impl SystemSpec {
    /// The system at its own version — `billing/v3`.
    pub fn reference(&self) -> String {
        format!("{}/{}", self.name, self.version)
    }

    /// The domain with this name.
    pub fn domain(&self, name: &QualifiedName) -> Option<&DomainSpec> {
        self.domains.iter().find(|domain| &domain.name == name)
    }

    /// The domain that declares `name`.
    ///
    /// The question every later validation asks: a binding checks that the event it listens for is
    /// owned by somebody, a generator asks which module a command belongs in, a diagnostic asks who
    /// to blame. Ownership is by **declaration**, not by namespace containment, so a name that sits
    /// under `billing.invoice` and is declared by nobody has no owner — which is the answer that
    /// makes a dangling reference visible instead of plausible.
    ///
    /// The domain's own name is not one of its members; look that up with [`SystemSpec::domain`].
    pub fn owner_of(&self, name: &QualifiedName) -> Option<&DomainSpec> {
        self.domains.iter().find(|domain| domain.declares(name))
    }

    /// What `name` is declared as, and by which domain.
    pub fn declaration_of(&self, name: &QualifiedName) -> Option<(&DomainSpec, MemberKind)> {
        self.domains
            .iter()
            .find_map(|domain| domain.kind_of(name).map(|kind| (domain, kind)))
    }

    /// Compiles several sources into one specification.
    ///
    /// This is the only way a [`SystemSpec`] is built — a single-document specification is a
    /// manifest of one — so there is exactly one place where duplicate declarations, an unsupported
    /// format and unresolved types are refused.
    ///
    /// Rejections:
    ///
    /// * no source declares the system, or two do;
    /// * a format this build does not implement;
    /// * a name declared by two sources, or by two domains, with both named;
    /// * a domain outside the system's namespace, or equal to it;
    /// * a type reference that resolves to nothing, or a cycle of them.
    ///
    /// Sources may contribute to the same domain — that is what makes `domains/invoice.yaml` and
    /// `domains/invoice-tax.yaml` legal — but not to the same declaration.
    pub fn merge(parts: impl IntoIterator<Item = SpecPart>) -> Result<Self, ValidationErrors> {
        let (system, errors) = Self::merge_reporting(parts);
        match system {
            Some(system) => errors.into_result(system),
            None => Err(errors),
        }
    }

    /// As [`SystemSpec::merge`], but hands back the graph it built as well as what is wrong with it.
    ///
    /// A failed merge still produces a usable system for every failure except a missing header, and
    /// the caller that assembles members needs one: without it, an unsupported format would hide
    /// every broken reference in the specification and the author would fix one problem per run.
    /// `None` therefore means only "no source declares the system" — with no namespace, no domain
    /// list and no type registry, there is nothing left to check anything against.
    pub(crate) fn merge_reporting(
        parts: impl IntoIterator<Item = SpecPart>,
    ) -> (Option<Self>, ValidationErrors) {
        let (system, mut errors) = Self::merge_reporting_with_reference_types(parts, &[]);
        if let Some(system) = &system {
            errors.extend(crate::primitive_admission::system(system));
        }
        (system, errors)
    }

    /// As [`Self::merge_reporting`], with additional types that may satisfy references while a
    /// complete [`crate::spec::Specification`] is assembled.
    ///
    /// Lifecycle state enums are derived from entities, rather than declared in a domain's type
    /// list. A declared struct may still refer to one (for example, a reusable view shape carrying
    /// an entity's `state`). Those derived enums participate in reference and inhabitation checks,
    /// but do not become declared system types; the complete specification owns them.
    pub(crate) fn merge_reporting_with_reference_types(
        parts: impl IntoIterator<Item = SpecPart>,
        reference_types: &[NamedType],
    ) -> (Option<Self>, ValidationErrors) {
        let parts: Vec<SpecPart> = parts.into_iter().collect();
        let mut assembly = Assembly::default();
        let header = assembly.resolve_header(&parts);

        for part in parts {
            assembly.absorb(part);
        }

        let Some(header) = header else {
            return (None, assembly.errors);
        };

        assembly.check_format(&header);
        assembly.check_namespace(&header.name);
        let errors = &mut assembly.errors;
        errors.extend(DomainSpec::validate_all(&assembly.domains));

        let types = build_registry(&assembly.types, &assembly.domains, reference_types, errors);

        let system = Self {
            name: header.name,
            version: header.version,
            format: header.format,
            domains: assembly.domains,
            types,
            naming: header.naming,
            summary: header.summary,
            preconditions: header.preconditions,
        };
        (Some(system), assembly.errors)
    }
}

/// Indexes every type in the system and checks that each one's references resolve.
fn build_registry(
    system_types: &[NamedType],
    domains: &[DomainSpec],
    reference_types: &[NamedType],
    errors: &mut ValidationErrors,
) -> TypeRegistry {
    let mut registry = TypeRegistry::new();
    for declared in system_types
        .iter()
        .chain(domains.iter().flat_map(|domain| domain.types.iter()))
    {
        if let Err(error) = registry.insert(declared.clone()) {
            errors.push(error);
        }
    }

    let mut reference_registry = registry.clone();
    for derived in reference_types {
        // A declaration that collides with a derived type is diagnosed when the complete
        // specification inserts its lifecycle types. Keeping the declared type here avoids
        // reporting the same duplicate twice during assembly.
        let _ = reference_registry.insert(derived.clone());
    }

    for declared in registry.iter() {
        for dependency in declared.dependencies() {
            errors.extend(reference_registry.resolve(
                &TypeRef::Named(dependency.clone()),
                &format!("types.{}", declared.name),
            ));
        }
    }

    check_inhabitation(&reference_registry, errors);

    registry
}

/// The named type a reference waits on before it is inhabited, if any.
///
/// `Optional`, `List` and `Map` are inhabited unconditionally: an absent value and an empty
/// collection are base cases, so a type that reaches itself only through one of them still has
/// values and a generator over it still terminates.
fn waits_on(reference: &TypeRef) -> Option<&QualifiedName> {
    match reference {
        TypeRef::Primitive(_) | TypeRef::Optional(_) | TypeRef::List(_) | TypeRef::Map(_, _) => {
            None
        }
        TypeRef::Named(name) => Some(name),
    }
}

/// What a declaration waits on: how many of the named types it lists must be inhabited before it
/// is, and those names, each once per reference. Zero when it is inhabited outright.
///
/// The union case is the whole point of this being about inhabitation rather than about cycles: a
/// union needs **one** variant that can be built, not all of them. `Expr = union {leaf: Integer,
/// pair: Pair}` with `Pair = struct {left: Expr, right: Expr}` describes a perfectly ordinary
/// expression tree — every value of it bottoms out in a `leaf` — and a rule that refused every cycle
/// of names would refuse it.
fn requirements(declared: &NamedType) -> (usize, Vec<&QualifiedName>) {
    match &declared.body {
        TypeBody::Newtype { of, .. } => {
            let named: Vec<&QualifiedName> = waits_on(of).into_iter().collect();
            (named.len(), named)
        }
        // Every field has to be buildable; a struct cannot omit one.
        TypeBody::Struct { fields, .. } => {
            let named: Vec<&QualifiedName> = fields
                .iter()
                .filter_map(|field| waits_on(&field.type_ref))
                .collect();
            (named.len(), named)
        }
        // A variant is a name, not a reference to another type; an enum with no variants is refused
        // by `NamedType`'s own conversion, so anything reaching here has at least one.
        TypeBody::Enum { .. } => (0, Vec::new()),
        // One buildable variant is enough, and a unit variant (ess/22) is always buildable.
        TypeBody::Union { variants, .. } => {
            let mut named = Vec::new();
            for variant in variants.values() {
                match variant.as_ref().and_then(waits_on) {
                    Some(name) => named.push(name),
                    None => return (0, Vec::new()),
                }
            }
            (1, named)
        }
    }
}

/// Every name a value can be built for: the least fixpoint, reached by a worklist.
///
/// Each declaration counts the requirements it still waits on, and each name knows the declarations
/// that wait on it. Marking a name inhabited tells only those, so every declaration and every
/// reference is looked at a bounded number of times, whatever order the names sort in. Rescanning
/// the whole registry until nothing changed took one pass per link of a chain whose base sorted
/// last. The least fixpoint is unique, so the order of the work does not change the set.
fn least_fixpoint(registry: &TypeRegistry) -> BTreeSet<QualifiedName> {
    let mut waiting: BTreeMap<&QualifiedName, usize> = BTreeMap::new();
    let mut waiters: BTreeMap<&QualifiedName, Vec<&QualifiedName>> = BTreeMap::new();
    let mut ready: Vec<&QualifiedName> = Vec::new();
    for declared in registry.iter() {
        visited();
        let (needed, named) = requirements(declared);
        if needed == 0 {
            ready.push(&declared.name);
            continue;
        }
        waiting.insert(&declared.name, needed);
        for name in named {
            waiters.entry(name).or_default().push(&declared.name);
        }
    }

    let mut inhabited = BTreeSet::new();
    while let Some(name) = ready.pop() {
        inhabited.insert(name.clone());
        for waiter in waiters.get(name).into_iter().flatten() {
            visited();
            // A union waits for one variant, so a second variant naming the same type finds it
            // already at zero and changes nothing.
            if let Some(remaining) = waiting.get_mut(waiter) {
                if *remaining > 0 {
                    *remaining -= 1;
                    if *remaining == 0 {
                        ready.push(waiter);
                    }
                }
            }
        }
    }
    inhabited
}

/// How much work the inhabitation check did: how many times it ran and how many declarations it
/// examined. Counted per thread, for tests that bound the work rather than the time. Not part of
/// any output.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TypeCheckWork {
    /// Runs of [`Inhabitation::of`] that computed the fixpoint.
    pub(crate) runs: u64,
    /// Declarations examined across those runs.
    pub(crate) visits: u64,
}

std::thread_local! {
    static TYPE_CHECK_WORK: std::cell::Cell<TypeCheckWork> =
        const { std::cell::Cell::new(TypeCheckWork { runs: 0, visits: 0 }) };
}

/// One declaration examined by the inhabitation check.
fn visited() {
    TYPE_CHECK_WORK.with(|work| {
        let mut counted = work.get();
        counted.visits += 1;
        work.set(counted);
    });
}

/// What `run` returns, and the inhabitation work done on this thread while it ran.
#[cfg(test)]
pub(crate) fn type_check_work<R>(run: impl FnOnce() -> R) -> (R, TypeCheckWork) {
    let before = TYPE_CHECK_WORK.with(std::cell::Cell::get);
    let result = run();
    let after = TYPE_CHECK_WORK.with(std::cell::Cell::get);
    (
        result,
        TypeCheckWork {
            runs: after.runs - before.runs,
            visits: after.visits - before.visits,
        },
    )
}

/// How many registries [`Inhabitation::of`] keeps its conclusion for on one thread: the
/// specification's registry with its lifecycle enums, and the declared types alone.
const CHECKED_KEPT: usize = 2;

/// One registry as the check read it, and what it concluded.
type Checked = (Vec<Reads>, Rc<Inhabitation>);

std::thread_local! {
    /// What [`Inhabitation::of`] last concluded on this thread, newest first, with what it read.
    static CHECKED: std::cell::RefCell<Vec<Checked>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Everything the inhabitation check reads of one declaration: its name, its kind and the type
/// references its body holds. Field names, tags, invariants and naming do not change what can be
/// built, so a registry whose invariants were rewritten still reads the same.
#[derive(Debug, PartialEq)]
struct Reads {
    name: QualifiedName,
    kind: &'static str,
    references: Vec<Option<TypeRef>>,
}

impl Reads {
    /// What the check reads of a body: its kind and its references, in declaration order.
    fn body(body: &TypeBody) -> (&'static str, Vec<Option<&TypeRef>>) {
        match body {
            TypeBody::Newtype { of, .. } => ("newtype", vec![Some(of)]),
            TypeBody::Struct { fields, .. } => (
                "struct",
                fields.iter().map(|field| Some(&field.type_ref)).collect(),
            ),
            TypeBody::Enum { .. } => ("enum", Vec::new()),
            TypeBody::Union { variants, .. } => {
                ("union", variants.values().map(Option::as_ref).collect())
            }
        }
    }

    /// What the check reads of every declaration of `registry`, in its order.
    fn of(registry: &TypeRegistry) -> Vec<Self> {
        registry
            .iter()
            .map(|declared| {
                let (kind, references) = Self::body(&declared.body);
                Self {
                    name: declared.name.clone(),
                    kind,
                    references: references
                        .into_iter()
                        .map(Option::<&TypeRef>::cloned)
                        .collect(),
                }
            })
            .collect()
    }

    /// Whether `registry` reads, declaration by declaration, as `reads`.
    fn same(reads: &[Self], registry: &TypeRegistry) -> bool {
        reads.len() == registry.len()
            && reads.iter().zip(registry.iter()).all(|(read, declared)| {
                let (kind, references) = Self::body(&declared.body);
                read.name == declared.name
                    && read.kind == kind
                    && read.references.iter().map(Option::as_ref).eq(references)
            })
    }
}

/// What the inhabitation fixpoint concluded about one registry, computed once.
///
/// Two answers, and the reason they travel together is that they are **not** the same set and one
/// of them is a trap. `inhabited` is which names a value can be built for; `refused` is which names
/// [`check_inhabitation`] actually says something about, which is the first set's complement
/// *minus* the declarations another pass already explains.
/// `story:structured-ring-is-refused-by-two-passes` asked the first question where it needed the
/// second, and `review-result:adversary-wave23-unit1-pass-1` measured what that costs: a literal
/// written into `Pick = struct {only: Missing}` was deferred to a refusal that never came and was
/// checked by no pass at all.
///
/// So `inhabited` stays private and [`refuses_declaration`](Self::refuses_declaration) is the whole
/// of what leaves this module. Asking the wrong one of these two is not a mistake a caller can
/// make.
pub(crate) struct Inhabitation {
    /// Every name a value can be built for.
    inhabited: BTreeSet<QualifiedName>,
    /// Every name [`check_inhabitation`] emits `self_reference` for.
    refused: BTreeSet<QualifiedName>,
}

impl Inhabitation {
    /// Run the fixpoint over `registry` and record both answers.
    ///
    /// A least-fixpoint rather than a cycle search: start with nothing known to be inhabited, then
    /// keep marking declarations whose requirements are met until nothing new can be marked.
    /// Whatever is left unmarked cannot be built — which is design §20's forbidden dependency
    /// cycle, stated as the property that actually matters instead of as the shape that usually
    /// causes it.
    ///
    /// Stating it the other way round was a real defect, not a stylistic difference: treating every
    /// union variant as required refused the expression tree above.
    ///
    /// Answered from what this thread last concluded when the registry reads the same to the check
    /// (see [`Reads`]): assembly checks the registry, and the validators after it, in assembly's
    /// own validation and in the compiler's revalidation of the assembled specification, ask about
    /// the same declarations again. `value_expression` asks about the system's declared types
    /// without the lifecycle enums, a different registry, so that one is checked once on its own.
    pub(crate) fn of(registry: &TypeRegistry) -> Rc<Self> {
        CHECKED.with(|checked| {
            let mut checked = checked.borrow_mut();
            if let Some(at) = checked
                .iter()
                .position(|(reads, _)| Reads::same(reads, registry))
            {
                let entry = checked.remove(at);
                let found = Rc::clone(&entry.1);
                checked.insert(0, entry);
                return found;
            }
            let found = Rc::new(Self::computed(registry));
            checked.insert(0, (Reads::of(registry), Rc::clone(&found)));
            checked.truncate(CHECKED_KEPT);
            found
        })
    }

    /// The fixpoint and the refused set, computed.
    fn computed(registry: &TypeRegistry) -> Self {
        TYPE_CHECK_WORK.with(|work| {
            let mut counted = work.get();
            counted.runs += 1;
            work.set(counted);
        });
        let inhabited = least_fixpoint(registry);
        let refused = registry
            .iter()
            .filter(|declared| !inhabited.contains(&declared.name))
            // An undeclared dependency is already reported as an unresolved reference, and a type
            // that is uninhabited only because one of its fields names nothing would be a second
            // message about the same mistake. The one skip, in the one place, so that every reader
            // of `refused` inherits it.
            .filter(|declared| !names_something_undeclared(declared, registry))
            .map(|declared| declared.name.clone())
            .collect();
        Self { inhabited, refused }
    }

    /// Whether [`check_inhabitation`] refuses the declaration `name`.
    ///
    /// Not "can a value of it exist": the two differ exactly on the declarations whose blocker is
    /// an undeclared name, and those get no `self_reference` here.
    ///
    /// **Also not "is a type reference holding `name` somebody else's to refuse".** Named for the
    /// declaration on purpose, because that is the whole of what this answers: a caller reasoning
    /// about a *type reference* — a literal's target, say — has to establish separately that the
    /// reference and the declaration stand or fall together, which they do only while nothing with
    /// a base case sits between them. `Optional<Pick>` is inhabited whatever `Pick` is, and a
    /// caller that read a refusal of `Pick` as a refusal of `Optional<Pick>` fell silent about a
    /// literal nobody else checked — `review-result:adversary-wave23-unit1-pass-2`. The walk in
    /// [`crate::binding`] pairs this with its own `base_cases == 0`; the name is the reminder that
    /// the pairing is the caller's to make.
    pub(crate) fn refuses_declaration(&self, name: &QualifiedName) -> bool {
        self.refused.contains(name)
    }
}

impl TypeRegistry {
    /// Every declaration `check_inhabitation` refuses: the ones no finite value can inhabit.
    ///
    /// The one termination rule, for a reader outside this crate that holds a closed registry of
    /// its own — a conformance fixture contract, say (beyond10x/ess#416). `Optional`, `List` and
    /// `Map` are base cases and a union needs one buildable variant, so a type that reaches itself
    /// only through one of those is absent from this set. Like `Inhabitation::refuses_declaration`
    /// it answers about declarations, and it is silent about one whose only blocker is a name the
    /// registry does not hold.
    #[must_use]
    pub fn without_finite_value(&self) -> BTreeSet<QualifiedName> {
        Inhabitation::of(self).refused.clone()
    }
}

/// Reports every type no value can inhabit.
///
/// The set is [`Inhabitation::refused`], and every other pass that stays silent because this one
/// speaks reads the same set rather than re-deriving it — having first established that what it is
/// staying silent about is one of *these* declarations.
fn check_inhabitation(registry: &TypeRegistry, errors: &mut ValidationErrors) {
    let found = Inhabitation::of(registry);

    for declared in registry.iter() {
        if !found.refuses_declaration(&declared.name) {
            continue;
        }
        // Naming what it is waiting for, not just that it is stuck: a fixpoint knows which
        // requirements were never met, and "requires X, which also cannot be built" is the sentence
        // an author can act on. Bare "this cannot exist" leaves them to find the other end.
        let blockers = unmet_requirements(declared, &found.inhabited);
        errors.push(
            ValidationError::new(
                ValidationCode::SelfReference,
                format!("types.{}", declared.name),
                format!(
                    "no value of `{}` can exist: it requires {}, which cannot be built either",
                    declared.name,
                    blockers
                        .iter()
                        .map(|name| format!("`{name}`"))
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
            )
            .with_hint(
                "break the requirement, put one step behind `Optional` or `List`, which have a \
                 base case, or give a union a variant that does not recurse",
            ),
        );
    }
}

/// The named types a declaration needs and which are themselves uninhabited.
///
/// For a struct, the fields that are stuck; for a union, every variant, because a union is only
/// stuck when all of them are. Sorted and deduplicated so the message is stable.
fn unmet_requirements(
    declared: &NamedType,
    inhabited: &BTreeSet<QualifiedName>,
) -> Vec<QualifiedName> {
    let mut blocked: BTreeSet<QualifiedName> = BTreeSet::new();
    let mut consider = |reference: &TypeRef| {
        if let TypeRef::Named(name) = reference {
            if !inhabited.contains(name) {
                blocked.insert(name.clone());
            }
        }
    };

    match &declared.body {
        TypeBody::Newtype { of, .. } => consider(of),
        TypeBody::Struct { fields, .. } => {
            for field in fields {
                consider(&field.type_ref);
            }
        }
        TypeBody::Enum { .. } => {}
        TypeBody::Union { variants, .. } => {
            for variant in variants.values().flatten() {
                consider(variant);
            }
        }
    }

    blocked.into_iter().collect()
}

/// Whether a declaration references a name the registry does not hold.
///
/// The inner walk recurses once per generic wrapper and does not count: a [`TypeRef`] cannot nest
/// past [`MAX_TYPE_DEPTH`](crate::types::MAX_TYPE_DEPTH), which its parser enforces, and this walk
/// stops at a `Named` leaf rather than following it into the registry.
fn names_something_undeclared(declared: &NamedType, registry: &TypeRegistry) -> bool {
    fn undeclared(reference: &TypeRef, registry: &TypeRegistry) -> bool {
        match reference {
            TypeRef::Named(name) => registry.get(name).is_none(),
            TypeRef::Optional(inner) | TypeRef::List(inner) => undeclared(inner, registry),
            TypeRef::Map(_, value) => undeclared(value, registry),
            TypeRef::Primitive(_) => false,
        }
    }

    match &declared.body {
        TypeBody::Newtype { of, .. } => undeclared(of, registry),
        TypeBody::Struct { fields, .. } => fields
            .iter()
            .any(|field| undeclared(&field.type_ref, registry)),
        TypeBody::Enum { .. } => false,
        TypeBody::Union { variants, .. } => variants
            .values()
            .flatten()
            .any(|variant| undeclared(variant, registry)),
    }
}

/// Who declared a name, and from where.
#[derive(Debug, Clone)]
pub(crate) struct Claim {
    source: Source,
    owner: Option<QualifiedName>,
    kind: MemberKind,
}

impl Claim {
    /// A declaration of a name as `kind`, in `source`, owned by `owner` or by the system itself.
    pub(crate) fn new(source: &Source, owner: Option<&QualifiedName>, kind: MemberKind) -> Self {
        Self {
            source: source.clone(),
            owner: owner.cloned(),
            kind,
        }
    }

    /// The kind this claim declares its name as.
    pub(crate) fn kind(&self) -> MemberKind {
        self.kind
    }

    /// The source that carries the declaration.
    pub(crate) fn source(&self) -> &Source {
        &self.source
    }

    /// The domain that claims the name, or `None` when it is the system's.
    pub(crate) fn owner(&self) -> Option<&QualifiedName> {
        self.owner.as_ref()
    }

    /// How the claimant reads in a message.
    fn owner_label(&self) -> String {
        self.owner.as_ref().map_or_else(
            || "the system itself".to_owned(),
            |owner| format!("`{owner}`"),
        )
    }

    /// The refusal of `second`, a later claim to the `name` this one already holds.
    ///
    /// One sentence for one fault, whichever reporter finds it: [`Assembly::claim`] for parts
    /// merged directly, and `spec.rs`'s `Collected::write` for a specification's documents, which
    /// hands the assembly one copy of each name and refuses the rest itself, converted or not.
    pub(crate) fn refuse(&self, name: &QualifiedName, second: &Self) -> ValidationError {
        let (first, claim) = (self, second);
        let (source, kind) = (&claim.source, claim.kind);
        let location = claim.owner.as_ref().map_or_else(
            || format!("system.{}", kind.field()),
            |owner| format!("domain {}.{}", owner, kind.field()),
        );
        let message = if first.source == claim.source {
            format!(
                "`{name}` is declared twice in `{source}`, as a {} and as a {kind}",
                first.kind
            )
        } else {
            format!(
                "`{name}` is declared in `{}` and in `{source}`",
                first.source
            )
        };
        ValidationError::new(ValidationCode::DuplicateDeclaration, location, message).with_hint(
            format!(
                "claimed by {} and by {}; a name has exactly one owner",
                first.owner_label(),
                claim.owner_label()
            ),
        )
    }
}

/// The state of a merge in progress.
#[derive(Debug, Default)]
struct Assembly {
    domains: Vec<DomainSpec>,
    index: BTreeMap<QualifiedName, usize>,
    claims: BTreeMap<QualifiedName, Claim>,
    types: Vec<NamedType>,
    errors: ValidationErrors,
}

impl Assembly {
    /// Finds the one source that declares the system, refusing zero and refusing two.
    fn resolve_header(&mut self, parts: &[SpecPart]) -> Option<SpecHeader> {
        let mut headers = parts
            .iter()
            .filter_map(|part| part.header.as_ref().map(|header| (&part.source, header)));

        let (first_source, first) = headers.next().or_else(|| {
            self.errors.push(
                // Nothing here references anything: a required declaration is simply absent,
                // which is a different fault from a declaration that declares nothing.
                ValidationError::new(
                    ValidationCode::MissingDeclaration,
                    "system",
                    "no source declares the system".to_owned(),
                )
                .with_hint(
                    "exactly one source carries `system:`, `version:` and `format:`; the others \
                     contribute domains to it",
                ),
            );
            None
        })?;

        for (source, other) in headers {
            self.errors.push(
                ValidationError::new(
                    ValidationCode::DuplicateDeclaration,
                    "system",
                    format!(
                        "the system is declared in `{first_source}` as `{}` and in `{source}` as \
                         `{}`",
                        first.name, other.name
                    ),
                )
                .with_hint("exactly one source declares the system"),
            );
        }

        Some(first.clone())
    }

    /// Refuses a format this build does not implement.
    fn check_format(&mut self, header: &SpecHeader) {
        if !header.format.is_supported() {
            self.errors.push(
                ValidationError::new(
                    // A specification format is not a protocol version, and a harness that treats
                    // them as one will go looking for the wrong document to upgrade.
                    ValidationCode::UnsupportedFormatVersion,
                    "system.format",
                    format!(
                        "this build implements specification format(s) {SUPPORTED_FORMATS:?}, not \
                         `{}`",
                        header.format
                    ),
                )
                .with_hint(
                    "upgrade the tooling that reads it rather than reinterpreting the document: a \
                     later format may mean something different by the same words; `ess specify \
                     formats` lists the formats this build implements and what each added",
                ),
            );
        }
    }

    /// Refuses a domain or a system-level type that does not sit inside the system.
    fn check_namespace(&mut self, system: &QualifiedName) {
        for declared in &self.types {
            if !declared.name.is_within(system) {
                // Declared, and declared in the wrong place: a conflict between two well-formed
                // declarations, not a reference with nothing behind it.
                self.errors.push(ValidationError::new(
                    ValidationCode::ConflictingDeclaration,
                    "system.types",
                    format!(
                        "`{}` is not inside the system `{system}`, so this specification cannot \
                         declare it",
                        declared.name
                    ),
                ));
            }
        }

        for domain in &self.domains {
            if &domain.name == system {
                self.errors.push(
                    ValidationError::new(
                        ValidationCode::SelfReference,
                        format!("domain {}", domain.name),
                        format!(
                            "`{}` is the system itself, not a domain inside it",
                            domain.name
                        ),
                    )
                    .with_hint(format!(
                        "give it a namespace of its own, such as `{system}.core`"
                    )),
                );
            } else if !domain.name.is_within(system) {
                self.errors.push(
                    ValidationError::new(
                        ValidationCode::ConflictingDeclaration,
                        format!("domain {}", domain.name),
                        format!("`{}` is not inside the system `{system}`", domain.name),
                    )
                    .with_hint(format!(
                        "a domain of `{system}` is named `{system}.something`"
                    )),
                );
            }
        }
    }

    /// Folds one source's contribution into the graph.
    fn absorb(&mut self, part: SpecPart) {
        let source = part.source;
        for declared in part.types {
            if self.claim(&declared.name, MemberKind::Type, None, &source) {
                self.types.push(declared);
            }
        }
        for domain in part.domains {
            self.absorb_domain(domain, &source);
        }
    }

    /// Folds one domain's declarations into the domain of that name, creating it if this is the
    /// first source to mention it.
    fn absorb_domain(&mut self, domain: DomainSpec, source: &Source) {
        let owner = domain.name.clone();
        let position = if let Some(position) = self.index.get(&owner).copied() {
            let existing = &self.domains[position];
            if !domain.naming.is_empty()
                && !existing.naming.is_empty()
                && existing.naming != domain.naming
            {
                self.errors.push(
                    // Several sources contributing to one domain is the supported case, so nothing
                    // is declared twice here; what cannot hold is two names for the same domain.
                    ValidationError::new(
                        ValidationCode::ConflictingDeclaration,
                        format!("domain {owner}.naming"),
                        format!("`{owner}` is named differently in `{source}` and elsewhere"),
                    )
                    .with_hint("one source names a domain; the others contribute to it"),
                );
            }
            position
        } else {
            let mut fresh = DomainSpec::new(owner.clone());
            fresh.naming = domain.naming.clone();
            self.domains.push(fresh);
            self.index.insert(owner.clone(), self.domains.len() - 1);
            self.domains.len() - 1
        };

        if self.domains[position].naming.is_empty() {
            self.domains[position].naming = domain.naming;
        }

        for declared in domain.types {
            if self.claim(&declared.name, MemberKind::Type, Some(&owner), source) {
                self.domains[position].types.push(declared);
            }
        }
        self.absorb_names(
            position,
            domain.entities,
            MemberKind::Entity,
            &owner,
            source,
        );
        self.absorb_names(
            position,
            domain.commands,
            MemberKind::Command,
            &owner,
            source,
        );
        self.absorb_names(position, domain.events, MemberKind::Event, &owner, source);
        // Errors before views: the order `spec.rs`'s `Collected` reads them in, so a name written as
        // both is refused against the same first copy whichever copy converts.
        self.absorb_names(position, domain.errors, MemberKind::Error, &owner, source);
        self.absorb_names(position, domain.views, MemberKind::View, &owner, source);
        self.absorb_names(position, domain.actors, MemberKind::Actor, &owner, source);
    }

    /// Adds every name of one kind that is not already claimed.
    fn absorb_names(
        &mut self,
        position: usize,
        names: Vec<QualifiedName>,
        kind: MemberKind,
        owner: &QualifiedName,
        source: &Source,
    ) {
        for name in names {
            if !self.claim(&name, kind, Some(owner), source) {
                continue;
            }
            let domain = &mut self.domains[position];
            match kind {
                MemberKind::Type => unreachable!("types are absorbed as declarations"),
                MemberKind::Entity => domain.entities.push(name),
                MemberKind::Command => domain.commands.push(name),
                MemberKind::Event => domain.events.push(name),
                MemberKind::View => domain.views.push(name),
                MemberKind::Error => domain.errors.push(name),
                MemberKind::Actor => domain.actors.push(name),
            }
        }
    }

    /// Records who declares `name`, refusing a second claim and naming both sources.
    ///
    /// A refused claim is dropped rather than added, so the merged graph never contains a name
    /// twice and the same conflict is not then reported a second time by
    /// [`DomainSpec::validate_all`].
    fn claim(
        &mut self,
        name: &QualifiedName,
        kind: MemberKind,
        owner: Option<&QualifiedName>,
        source: &Source,
    ) -> bool {
        let claim = Claim::new(source, owner, kind);
        let Some(first) = self.claims.get(name) else {
            self.claims.insert(name.clone(), claim);
            return true;
        };
        self.errors.push(first.refuse(name, &claim));
        false
    }
}

/// A system header with its domains inline, for writing a manifest in a test as one string.
///
/// **This is not a document shape the tooling reads.** The specification document is
/// [`RawSpecFile`](crate::spec::RawSpecFile) — the type the JSON Schema is generated from, the CLI
/// parses and `examples/billing/` is written in. The two disagree about what `domains:` means: here
/// it is a list of domain objects carrying member *names*, there it is the header's roster of
/// domain *names*, so `examples/billing/system.yaml` does not parse as one of these. Two public
/// types that look like the same document and are not is a trap, and this one was reachable and
/// read by nothing, so it is compiled out of the shipped crate.
///
/// Unknown fields are refused — the component, interaction and topology layers (design §5, §7, §8)
/// are not modelled yet, and a document carrying them should be told so rather than have them
/// silently dropped.
#[cfg(test)]
#[derive(Debug, Clone, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawSystemSpec {
    /// The specification language, defaulting to `ess/1`.
    #[serde(default)]
    pub format: Option<FormatVersion>,
    /// The system's namespace. Present in exactly one source.
    #[serde(default, alias = "name")]
    pub system: Option<QualifiedName>,
    /// The system's own version, defaulting to `v1`.
    #[serde(default)]
    pub version: Option<Version>,
    /// The domains this source declares.
    #[serde(default)]
    pub domains: Vec<RawDomainSpec>,
    /// Types belonging to the system rather than to any one domain.
    #[serde(default)]
    pub types: Vec<crate::types::RawNamedType>,
    /// What the system is called on the wire, and what a person is shown.
    #[serde(default)]
    pub naming: Naming,
    /// What the system is, in one paragraph.
    #[serde(default)]
    pub summary: Option<String>,
}

#[cfg(test)]
impl RawSystemSpec {
    /// Turns one parsed document into the contribution it makes.
    ///
    /// The domains are validated here, where the document's own structure is still the subject.
    /// Everything that needs to see the other sources happens in [`SystemSpec::merge`].
    pub(crate) fn into_part(self, source: impl Into<Source>) -> Result<SpecPart, ValidationErrors> {
        let (part, errors) = self.split(source);
        errors.into_result(part)
    }

    /// What this document contributes, and everything wrong with it.
    ///
    /// Separate from [`RawSystemSpec::into_part`] so that a document with one unreadable domain
    /// still reaches [`SystemSpec::merge`]. Otherwise a misplaced command would hide an unsupported
    /// format, and the author would fix one problem only to be told about the next.
    fn split(self, source: impl Into<Source>) -> (SpecPart, ValidationErrors) {
        let source = source.into();
        let mut errors = ValidationErrors::new();

        if self.system.is_none()
            && (self.format.is_some()
                || self.version.is_some()
                || self.summary.is_some()
                || !self.naming.is_empty())
        {
            errors.push(
                // A required declaration is absent; nothing here is a reference.
                ValidationError::new(
                    ValidationCode::MissingDeclaration,
                    format!("{source}.system"),
                    "this source sets system-level fields but does not declare `system:`"
                        .to_owned(),
                )
                .with_hint(
                    "the source that carries the format and version is the one that names the \
                     system",
                ),
            );
        }

        let header = self.system.map(|name| SpecHeader {
            name,
            version: self.version.unwrap_or(Version::V1),
            format: self.format.unwrap_or(FormatVersion::V1),
            naming: self.naming,
            summary: self.summary,
            preconditions: Vec::new(),
        });

        let mut domains = Vec::with_capacity(self.domains.len());
        for raw in self.domains {
            match DomainSpec::try_from(raw) {
                Ok(domain) => domains.push(domain),
                Err(found) => errors.extend(found),
            }
        }

        let mut types = Vec::with_capacity(self.types.len());
        for raw in self.types {
            match NamedType::try_from(raw) {
                Ok(declared) => types.push(declared),
                Err(found) => errors.extend(found),
            }
        }

        (
            SpecPart {
                source,
                header,
                domains,
                types,
            },
            errors,
        )
    }
}

#[cfg(test)]
impl TryFrom<RawSystemSpec> for SystemSpec {
    type Error = ValidationErrors;

    fn try_from(raw: RawSystemSpec) -> Result<Self, Self::Error> {
        let (part, mut errors) = raw.split(Source::document());
        match Self::merge([part]) {
            Ok(system) => errors.into_result(system),
            Err(found) => {
                errors.extend(found);
                Err(errors)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Primitive, TypeBody};

    fn name(value: &str) -> QualifiedName {
        QualifiedName::new(value).expect("a valid name")
    }

    fn system(yaml: &str) -> Result<SystemSpec, ValidationErrors> {
        let raw: RawSystemSpec = ess_yaml::from_str(yaml).expect("document parses");
        SystemSpec::try_from(raw)
    }

    /// Whatever a document was refused for, or nothing when it was accepted.
    fn system_errors(yaml: &str) -> ValidationErrors {
        system(yaml).err().unwrap_or_default()
    }

    fn part(source: &str, yaml: &str) -> SpecPart {
        let raw: RawSystemSpec = ess_yaml::from_str(yaml).expect("document parses");
        raw.into_part(source).expect("the document is well formed")
    }

    fn newtype(qualified: &str, of: Primitive) -> NamedType {
        NamedType {
            reading: None,
            name: name(qualified),
            body: TypeBody::Newtype {
                alphabet: None,
                prefix: None,
                of: TypeRef::Primitive(of),
                invariants: Vec::new(),
            },
            naming: Naming::default(),
        }
    }

    const BILLING: &str = r"
format: ess/1
system: billing
version: v1
summary: Invoicing, and the mail it sends.
domains:
  - domain: billing.invoice
    entities: [Invoice]
    commands: [CreateInvoice]
    events: [InvoiceCreated]
    views: [InvoiceById]
    errors: [InvalidAmount]
  - domain: billing.email
    commands: [SendEmail]
    events: [EmailSent]
";

    #[test]
    fn a_format_version_round_trips_and_nothing_else_is_read_as_one() {
        assert_eq!(FormatVersion::parse("ess/1").expect("parses").major(), 1);
        assert_eq!(FormatVersion::V1.to_string(), "ess/1");
        assert_eq!(
            FormatVersion::parse("ess/7").expect("parses").to_string(),
            "ess/7"
        );

        let wrong_language = FormatVersion::parse("openapi/3").expect_err("not an ESS document");
        assert!(
            wrong_language.to_string().contains("written `ess/1`"),
            "{wrong_language}"
        );
        assert!(
            FormatVersion::parse("ess/0").is_err(),
            "zero invites `unversioned`"
        );
        assert!(
            FormatVersion::parse("1").is_err(),
            "the prefix is part of the spelling"
        );
        assert!(FormatVersion::V1.is_supported());
        assert!(FormatVersion::V2.is_supported());
        assert!(FormatVersion::V3.is_supported());
        assert!(FormatVersion::V4.is_supported());
        assert!(FormatVersion::V5.is_supported());
        assert!(FormatVersion::V6.is_supported());
        assert!(FormatVersion::V7.is_supported());
        assert!(FormatVersion::V8.is_supported());
        assert!(FormatVersion::V9.is_supported());
        assert!(FormatVersion::V10.is_supported());
        assert!(FormatVersion::V11.is_supported());
        assert!(FormatVersion::V12.is_supported());
        assert!(FormatVersion::V13.is_supported());
        assert!(
            FormatVersion::parse("ess/22")
                .expect("ess/22 parses")
                .is_supported(),
            "the coordinated syntax bundle admits ess/22"
        );
        assert!(!FormatVersion::parse("ess/99")
            .expect("parses")
            .is_supported());
    }

    #[test]
    fn a_format_hint_names_the_source_that_declares_the_system() {
        assert_eq!(
            FormatVersion::V18.declaration_hint(),
            "write `format: ess/18` on the source that declares the system"
        );
        assert_eq!(
            FormatVersion::V18.declaration_hint(),
            crate::declaration_hint!(18)
        );
        assert_eq!(
            FormatVersion::V31.declaration_hint(),
            crate::declaration_hint!(31)
        );
    }

    #[test]
    fn a_document_in_a_later_format_is_refused_rather_than_guessed_at() {
        let errors = system(
            r"
format: ess/99
system: billing
",
        )
        .expect_err("a format this build does not implement");

        assert!(
            errors.contains(ValidationCode::UnsupportedFormatVersion),
            "{errors}"
        );
        let error = &errors.as_slice()[0];
        assert_eq!(error.location, "system.format");
        assert!(error.message.contains("ess/99"), "{error}");
        assert!(
            error
                .hint
                .as_deref()
                .expect("a hint")
                .contains("upgrade the tooling"),
            "the remedy is to upgrade, never to reinterpret: {error}"
        );
    }

    #[test]
    fn a_system_is_assembled_from_one_document() {
        let spec = system(BILLING).expect("validates");

        assert_eq!(spec.reference(), "billing/v1");
        assert_eq!(spec.format, FormatVersion::V1);
        assert_eq!(spec.domains.len(), 2);
        assert_eq!(
            spec.summary.as_deref(),
            Some("Invoicing, and the mail it sends.")
        );
        assert_eq!(
            spec.domain(&name("billing.invoice"))
                .expect("declared")
                .commands,
            vec![name("billing.invoice.CreateInvoice")]
        );
        assert!(spec.domain(&name("billing.shipping")).is_none());
    }

    #[test]
    fn owner_of_answers_for_a_name_in_each_domain_and_for_one_that_is_owned_by_nobody() {
        let spec = system(BILLING).expect("validates");

        assert_eq!(
            spec.owner_of(&name("billing.invoice.CreateInvoice"))
                .map(|domain| domain.name.to_string()),
            Some("billing.invoice".to_owned())
        );
        assert_eq!(
            spec.owner_of(&name("billing.email.EmailSent"))
                .map(|domain| domain.name.to_string()),
            Some("billing.email".to_owned())
        );
        assert!(
            spec.owner_of(&name("billing.invoice.CancelInvoice"))
                .is_none(),
            "a name inside a domain's namespace that nobody declared has no owner; that is what \
             makes a dangling reference visible"
        );
        assert!(
            spec.owner_of(&name("billing.invoice")).is_none(),
            "a domain is not one of its own members"
        );
        assert_eq!(
            spec.declaration_of(&name("billing.invoice.InvoiceById"))
                .map(|(_, kind)| kind),
            Some(MemberKind::View)
        );
    }

    #[test]
    fn a_name_declared_in_two_domains_is_refused() {
        // Built rather than parsed: read from a document, `billing.email` claiming a
        // `billing.invoice` name is refused one step earlier, by the namespace rule. That is the
        // point — the two rules together leave no way for one name to have two owners.
        let invoice = DomainSpec {
            events: vec![name("billing.invoice.InvoiceCreated")],
            ..DomainSpec::new(name("billing.invoice"))
        };
        let email = DomainSpec {
            events: vec![name("billing.invoice.InvoiceCreated")],
            ..DomainSpec::new(name("billing.email"))
        };

        let errors = Manifest::new()
            .with(part("system.yaml", "system: billing"))
            .with(SpecPart::new("domains/invoice.yaml").with_domain(invoice))
            .with(SpecPart::new("domains/email.yaml").with_domain(email))
            .compile()
            .expect_err("two owners for one event");

        assert!(
            errors.contains(ValidationCode::DuplicateDeclaration),
            "{errors}"
        );
        let error = errors
            .as_slice()
            .iter()
            .find(|error| error.code == ValidationCode::DuplicateDeclaration)
            .expect("the contested claim");
        assert!(
            error.message.contains("billing.invoice.InvoiceCreated"),
            "the refusal names what is contested: {error}"
        );
        let hint = error.hint.as_deref().expect("a hint");
        assert!(
            hint.contains("`billing.invoice`") && hint.contains("`billing.email`"),
            "and both claimants: {error}"
        );
    }

    #[test]
    fn a_member_outside_its_domains_namespace_is_refused() {
        let errors = system(
            r"
system: billing
domains:
  - domain: billing.invoice
    commands: [billing.email.SendEmail]
",
        )
        .expect_err("not this domain's command");

        assert!(
            errors.contains(ValidationCode::ConflictingDeclaration),
            "{errors}"
        );
        assert!(
            errors
                .to_string()
                .contains("is not inside `billing.invoice`"),
            "{errors}"
        );
    }

    #[test]
    fn a_domain_outside_the_system_is_refused() {
        let errors = system(
            r"
system: billing
domains:
  - domain: shipping.parcel
    commands: [DispatchParcel]
",
        )
        .expect_err("not this system's domain");

        assert!(
            errors.contains(ValidationCode::ConflictingDeclaration),
            "{errors}"
        );
        assert!(
            errors
                .to_string()
                .contains("is not inside the system `billing`"),
            "{errors}"
        );
    }

    #[test]
    fn a_domain_that_is_the_system_itself_is_refused() {
        let errors = system(
            r"
system: billing
domains:
  - domain: billing
    commands: [CreateInvoice]
",
        )
        .expect_err("the system is not one of its own domains");

        assert!(errors.contains(ValidationCode::SelfReference), "{errors}");
        assert!(
            errors.to_string().contains("is the system itself"),
            "{errors}"
        );
    }

    #[test]
    fn every_domains_types_land_in_one_registry() {
        let spec = system(
            r"
system: billing
types:
  - name: billing.Money
    kind: newtype
    of: Decimal
domains:
  - domain: billing.invoice
    types:
      - name: InvoiceId
        kind: newtype
        of: Uuid
  - domain: billing.email
    types:
      - name: Address
        kind: newtype
        of: String
",
        )
        .expect("validates");

        assert_eq!(
            spec.types.len(),
            3,
            "system-level and domain-local, in one index"
        );
        assert!(spec.types.get(&name("billing.invoice.InvoiceId")).is_some());
        assert!(spec.types.get(&name("billing.email.Address")).is_some());
        assert!(spec.types.get(&name("billing.Money")).is_some());
        assert_eq!(
            spec.owner_of(&name("billing.Money")),
            None,
            "a system-level type belongs to no domain"
        );
    }

    #[test]
    fn a_type_reference_that_resolves_to_nothing_is_refused() {
        let errors = system(
            r"
system: billing
domains:
  - domain: billing.invoice
    types:
      - name: Line
        kind: struct
        fields:
          - name: amount
            type: billing.Money
",
        )
        .expect_err("`billing.Money` was never declared");

        assert!(
            errors.contains(ValidationCode::UndeclaredReference),
            "{errors}"
        );
        let error = &errors.as_slice()[0];
        assert_eq!(error.location, "types.billing.invoice.Line");
        assert!(error.message.contains("billing.Money"), "{error}");
    }

    #[test]
    fn two_partial_specifications_merge_into_one_graph() {
        let manifest = Manifest::new()
            .with(part(
                "system.yaml",
                r"
format: ess/1
system: billing
version: v2
",
            ))
            .with(part(
                "domains/invoice.yaml",
                r"
domains:
  - domain: billing.invoice
    commands: [CreateInvoice]
    events: [InvoiceCreated]
",
            ))
            .with(part(
                "domains/email.yaml",
                r"
domains:
  - domain: billing.email
    commands: [SendEmail]
",
            ));

        assert_eq!(manifest.len(), 3);
        assert_eq!(
            manifest
                .sources()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            vec!["system.yaml", "domains/invoice.yaml", "domains/email.yaml"]
        );

        let spec = manifest.compile().expect("three files, one graph");
        assert_eq!(spec.reference(), "billing/v2");
        assert_eq!(spec.domains.len(), 2);
        assert_eq!(
            spec.owner_of(&name("billing.email.SendEmail"))
                .map(|domain| domain.name.to_string()),
            Some("billing.email".to_owned())
        );
    }

    #[test]
    fn two_sources_may_contribute_to_the_same_domain() {
        let spec = Manifest::new()
            .with(part("system.yaml", "system: billing"))
            .with(part(
                "domains/invoice.yaml",
                r"
domains:
  - domain: billing.invoice
    commands: [CreateInvoice]
",
            ))
            .with(part(
                "domains/invoice-tax.yaml",
                r"
domains:
  - domain: billing.invoice
    commands: [ApplyTax]
",
            ))
            .compile()
            .expect("one domain, split across two files, is the point of \u{a7}24");

        let invoice = spec.domain(&name("billing.invoice")).expect("declared");
        assert_eq!(
            invoice.commands,
            vec![
                name("billing.invoice.CreateInvoice"),
                name("billing.invoice.ApplyTax")
            ]
        );
        assert_eq!(spec.domains.len(), 1, "one domain, not two");
    }

    #[test]
    fn the_same_command_declared_by_two_sources_is_refused_naming_both() {
        let errors = Manifest::new()
            .with(part("system.yaml", "system: billing"))
            .with(part(
                "domains/invoice.yaml",
                r"
domains:
  - domain: billing.invoice
    commands: [CreateInvoice]
",
            ))
            .with(part(
                "domains/invoice-tax.yaml",
                r"
domains:
  - domain: billing.invoice
    commands: [CreateInvoice]
",
            ))
            .compile()
            .expect_err("one command, two files");

        assert_eq!(errors.len(), 1, "one conflict, reported once: {errors}");
        let error = &errors.as_slice()[0];
        assert_eq!(error.code, ValidationCode::DuplicateDeclaration);
        assert_eq!(error.location, "domain billing.invoice.commands");
        assert!(
            error.message.contains("`domains/invoice.yaml`")
                && error.message.contains("`domains/invoice-tax.yaml`"),
            "a cross-file conflict is only fixable if the message names both files: {error}"
        );
    }

    #[test]
    fn a_system_level_type_declared_by_two_sources_is_refused_naming_both() {
        let errors = Manifest::new()
            .with(part("system.yaml", "system: billing"))
            .with(
                SpecPart::new("types/money.yaml")
                    .with_type(newtype("billing.Money", Primitive::Decimal)),
            )
            .with(
                SpecPart::new("types/money-again.yaml")
                    .with_type(newtype("billing.Money", Primitive::Decimal)),
            )
            .compile()
            .expect_err("one type, two files");

        assert!(
            errors.contains(ValidationCode::DuplicateDeclaration),
            "{errors}"
        );
        let rendered = errors.to_string();
        assert!(rendered.contains("`types/money.yaml`"), "{rendered}");
        assert!(rendered.contains("`types/money-again.yaml`"), "{rendered}");
        assert!(
            rendered.contains("the system itself"),
            "and says who claims it: {rendered}"
        );
    }

    #[test]
    fn a_specification_with_no_header_is_refused() {
        let errors = Manifest::new()
            .with(part(
                "domains/invoice.yaml",
                r"
domains:
  - domain: billing.invoice
    commands: [CreateInvoice]
",
            ))
            .compile()
            .expect_err("nothing says what system this is");

        assert_eq!(errors.len(), 1);
        let error = &errors.as_slice()[0];
        assert_eq!(
            error.code,
            ValidationCode::MissingDeclaration,
            "nothing is referenced here; a required declaration is missing: {error}"
        );
        assert_eq!(error.location, "system");
        assert!(
            error.message.contains("no source declares the system"),
            "{error}"
        );
    }

    #[test]
    fn two_headers_are_refused_naming_both_sources() {
        let errors = Manifest::new()
            .with(part("system.yaml", "system: billing"))
            .with(part("other.yaml", "system: shipping"))
            .compile()
            .expect_err("two systems in one specification");

        assert!(
            errors.contains(ValidationCode::DuplicateDeclaration),
            "{errors}"
        );
        let rendered = errors.to_string();
        assert!(
            rendered.contains("`system.yaml`") && rendered.contains("`other.yaml`"),
            "{rendered}"
        );
        assert!(rendered.contains("shipping"), "{rendered}");
    }

    #[test]
    fn a_fragment_that_sets_system_level_fields_without_naming_the_system_is_refused() {
        let raw: RawSystemSpec =
            ess_yaml::from_str("format: ess/1\nversion: v2\n").expect("document parses");
        let errors = raw
            .into_part("domains/invoice.yaml")
            .expect_err("a format without a system");

        assert!(
            errors.contains(ValidationCode::MissingDeclaration),
            "{errors}"
        );
        assert_eq!(errors.as_slice()[0].location, "domains/invoice.yaml.system");
    }

    #[test]
    fn a_specification_reports_every_problem_in_one_run() {
        let errors = system(
            r"
format: ess/99
system: billing
domains:
  - domain: shipping.parcel
    commands: [DispatchParcel]
  - domain: billing.invoice
    commands: [billing.email.SendEmail]
",
        )
        .expect_err("three unrelated problems");

        assert!(errors.len() >= 3, "one run, every problem: {errors}");
        assert!(
            errors.contains(ValidationCode::UnsupportedFormatVersion),
            "{errors}"
        );
        assert!(
            errors.contains(ValidationCode::ConflictingDeclaration),
            "{errors}"
        );
    }

    #[test]
    fn a_wire_name_change_does_not_move_the_system() {
        let spec = system(
            r"
system: billing
naming:
  wire: billing-api
  display: Billing
domains:
  - domain: billing.invoice
    naming:
      wire: invoices
",
        )
        .expect("validates");

        assert_eq!(spec.naming.wire_or(&spec.name), "billing-api");
        assert_eq!(spec.naming.display_or(&spec.name), "Billing");
        assert_eq!(
            spec.name.to_string(),
            "billing",
            "the identity is untouched"
        );
        let invoice = spec.domain(&name("billing.invoice")).expect("declared");
        assert_eq!(invoice.naming.wire_or(&invoice.name), "invoices");
    }

    #[test]
    fn two_types_that_cannot_be_built_without_each_other_are_refused() {
        let errors = system(
            r"
system: billing
types:
  - name: billing.Loop
    kind: newtype
    of: billing.Loop2
  - name: billing.Loop2
    kind: newtype
    of: billing.Loop
",
        )
        .expect_err("neither has a value, and a generator over them does not terminate");

        assert!(errors.contains(ValidationCode::SelfReference), "{errors}");
        let error = errors
            .as_slice()
            .iter()
            .find(|error| error.code == ValidationCode::SelfReference)
            .expect("the cycle");
        assert!(
            error.message.contains("`billing.Loop`") && error.message.contains("`billing.Loop2`"),
            "the refusal names the way round: {error}"
        );
    }

    #[test]
    fn an_expression_tree_is_not_a_forbidden_cycle() {
        // The defect this rule used to have. `Expr` reaches itself through `Pair`, so a check that
        // refused every cycle of required names refused it — but every value of `Expr` bottoms out
        // in a `leaf`, so the type is perfectly ordinary and a generator over it terminates. A union
        // needs *one* buildable variant, not all of them.
        let errors = system_errors(
            r"
system: billing
version: v1
types:
  - name: billing.Expr
    kind: union
    tag: kind
    variants:
      leaf: Integer
      pair: billing.Pair
  - name: billing.Pair
    kind: struct
    fields:
      - name: left
        type: billing.Expr
      - name: right
        type: billing.Expr
",
        );
        assert!(
            !errors.contains(ValidationCode::SelfReference),
            "an expression tree is a legitimate specification: {errors}"
        );
    }

    #[test]
    fn a_union_whose_every_variant_recurses_is_refused() {
        // The other side of the same rule, so it cannot be loosened into accepting everything.
        let errors = system_errors(
            r"
system: billing
version: v1
types:
  - name: billing.Endless
    kind: union
    tag: kind
    variants:
      left: billing.Endless
      right: billing.Pair
  - name: billing.Pair
    kind: struct
    fields:
      - name: only
        type: billing.Endless
",
        );
        assert!(errors.contains(ValidationCode::SelfReference), "{errors}");
    }

    #[test]
    fn a_type_that_wraps_itself_is_refused_once_and_not_followed() {
        let errors = system(
            r"
system: billing
types:
  - name: billing.Knot
    kind: struct
    fields:
      - name: inner
        type: billing.Knot
",
        )
        .expect_err("a struct that contains itself has no smallest value");

        assert_eq!(errors.len(), 1, "one cycle, reported once: {errors}");
        assert_eq!(errors.as_slice()[0].code, ValidationCode::SelfReference);
        assert_eq!(errors.as_slice()[0].location, "types.billing.Knot");
    }

    #[test]
    fn a_type_that_reaches_itself_only_through_a_base_case_is_allowed() {
        let spec = system(
            r"
system: billing
types:
  - name: billing.Node
    kind: struct
    fields:
      - name: parent
        type: Optional<billing.Node>
      - name: children
        type: List<billing.Node>
",
        )
        .expect("an absent value and an empty list are values, so the type has some");

        assert_eq!(spec.types.len(), 1);
    }

    #[test]
    fn an_actor_declared_by_a_domain_is_claimed_like_every_other_member() {
        let spec = system(
            r"
system: billing
domains:
  - domain: billing.invoice
    actors: [Customer]
",
        )
        .expect("validates");

        assert_eq!(
            spec.owner_of(&name("billing.invoice.Customer"))
                .map(|domain| domain.name.to_string()),
            Some("billing.invoice".to_owned()),
            "a merge that dropped actors would leave every one of them owned by nobody"
        );
        assert_eq!(
            spec.declaration_of(&name("billing.invoice.Customer"))
                .map(|(_, kind)| kind),
            Some(MemberKind::Actor)
        );
    }

    #[test]
    fn a_type_declared_by_a_domain_and_by_the_system_has_one_owner() {
        let errors = system(
            r"
system: billing
types:
  - name: billing.invoice.Money
    kind: newtype
    of: Decimal
domains:
  - domain: billing.invoice
    types:
      - name: Money
        kind: newtype
        of: Decimal
",
        )
        .expect_err("one type, two claimants");

        assert!(
            errors.contains(ValidationCode::DuplicateDeclaration),
            "{errors}"
        );
        assert!(
            errors.to_string().contains("the system itself"),
            "the message says who else claims it: {errors}"
        );
    }
}

#[cfg(test)]
mod format_version_tests {
    use super::FormatVersion;

    #[test]
    fn the_format_pattern_accepts_exactly_what_the_parser_accepts() {
        // The pattern is what an editor enforces; the parser is what the build enforces. A document
        // one accepts and the other refuses is a contradiction this repository published itself.
        let matches = |value: &str| {
            value
                .strip_prefix(FormatVersion::PREFIX)
                .is_some_and(|digits| {
                    let mut characters = digits.chars();
                    characters
                        .next()
                        .is_some_and(|first| first.is_ascii_digit() && first != '0')
                        && characters.all(|character| character.is_ascii_digit())
                })
        };

        for accepted in ["ess/1", "ess/2", "ess/10", "ess/11", "ess/12", "ess/13"] {
            assert!(
                FormatVersion::parse(accepted).is_ok(),
                "{accepted} should parse"
            );
            assert!(
                matches(accepted),
                "the schema rejects `{accepted}`, which parses"
            );
        }
        for refused in [
            "ess/0", "ess/01", "ess/+1", "ess/", "1", "", "esss/1", "ess/1.0",
        ] {
            assert!(
                FormatVersion::parse(refused).is_err(),
                "{refused} should not parse"
            );
            assert!(
                !matches(refused),
                "the schema accepts `{refused}`, which the parser refuses"
            );
        }
    }
}

/// The inhabitation check is held to a work bound, not a clock: how many declarations it examines,
/// whatever order their names sort in.
#[cfg(test)]
mod type_check_work_tests {
    use super::*;
    use crate::types::RawNamedType;

    fn declared(yaml: &str) -> NamedType {
        let raw: RawNamedType = ess_yaml::from_str(yaml).expect("the document is well formed");
        NamedType::try_from(raw).expect("the declaration is well formed")
    }

    fn registry(declarations: &[String]) -> TypeRegistry {
        let mut registry = TypeRegistry::new();
        for yaml in declarations {
            registry
                .insert(declared(yaml))
                .expect("one declaration per name");
        }
        registry
    }

    /// A chain of `length` newtypes, each over the next, the last over `String`. With `base_last`
    /// the base's name sorts after every other name; otherwise before.
    fn chain(length: usize, base_last: bool) -> TypeRegistry {
        let declarations: Vec<String> = (0..length)
            .map(|index| {
                let of = match (base_last, index) {
                    (true, last) if last + 1 == length => "String".to_owned(),
                    (true, _) => format!("shop.order.Ticket{:04}", index + 1),
                    (false, 0) => "String".to_owned(),
                    (false, _) => format!("shop.order.Ticket{:04}", index - 1),
                };
                format!("{{name: shop.order.Ticket{index:04}, kind: newtype, of: {of}}}")
            })
            .collect();
        registry(&declarations)
    }

    fn reference_inhabited(reference: &TypeRef, inhabited: &BTreeSet<QualifiedName>) -> bool {
        match reference {
            TypeRef::Primitive(_)
            | TypeRef::Optional(_)
            | TypeRef::List(_)
            | TypeRef::Map(_, _) => true,
            TypeRef::Named(name) => inhabited.contains(name),
        }
    }

    fn body_inhabited(declared: &NamedType, inhabited: &BTreeSet<QualifiedName>) -> bool {
        match &declared.body {
            TypeBody::Newtype { of, .. } => reference_inhabited(of, inhabited),
            TypeBody::Struct { fields, .. } => fields
                .iter()
                .all(|field| reference_inhabited(&field.type_ref, inhabited)),
            TypeBody::Enum { .. } => true,
            TypeBody::Union { variants, .. } => variants.values().any(|variant| {
                variant
                    .as_ref()
                    .is_none_or(|variant| reference_inhabited(variant, inhabited))
            }),
        }
    }

    /// The fixpoint as it was first written: rescan every declaration until nothing new is marked.
    /// The reference the check is compared against.
    fn rescanned(registry: &TypeRegistry) -> BTreeSet<QualifiedName> {
        let mut inhabited = BTreeSet::new();
        loop {
            let mut grew = false;
            for declared in registry.iter() {
                if !inhabited.contains(&declared.name) && body_inhabited(declared, &inhabited) {
                    inhabited.insert(declared.name.clone());
                    grew = true;
                }
            }
            if !grew {
                return inhabited;
            }
        }
    }

    #[test]
    fn a_chain_is_checked_in_linear_work_whichever_way_its_names_sort() {
        // Rescanning the registry until nothing changed examined 512 declarations for the base
        // first, and 512 * 513 / 2 = 131,328 for the base last (one pass per link, each pass over
        // every link not yet marked). The worklist examines each declaration once and follows
        // each reference once: 2 * 512 - 1 = 1,023 either way.
        const LENGTH: usize = 512;
        let mut visits = Vec::new();
        for base_last in [false, true] {
            let types = chain(LENGTH, base_last);
            let (found, work) = type_check_work(|| Inhabitation::of(&types));
            assert_eq!(found.inhabited.len(), LENGTH, "every link has a value");
            assert!(found.refused.is_empty());
            assert!(
                work.visits <= 3 * LENGTH as u64,
                "a chain of {LENGTH} types with its base sorting {} took {} visits, more than {}",
                if base_last { "last" } else { "first" },
                work.visits,
                3 * LENGTH
            );
            visits.push(work.visits);
        }
        assert_eq!(
            visits[0], visits[1],
            "the order names sort in costs nothing"
        );
    }

    #[test]
    fn the_check_concludes_what_the_rescanning_fixpoint_concludes() {
        let cases: Vec<Vec<&str>> = vec![
            vec![
                "{name: shop.order.Zeta, kind: struct, fields: [{name: eta, type: shop.order.Eta}]}",
                "{name: shop.order.Eta, kind: newtype, of: shop.order.Zeta}",
                "{name: shop.order.Alpha, kind: struct, fields: [{name: beta, type: shop.order.Beta}, {name: n, type: Integer}]}",
                "{name: shop.order.Beta, kind: union, tag: kind, variants: {one: shop.order.Alpha, two: shop.order.Gamma}}",
                "{name: shop.order.Gamma, kind: newtype, of: shop.order.Beta}",
                "{name: shop.order.Waits, kind: newtype, of: shop.order.Alpha}",
                "{name: shop.order.Odd, kind: struct, fields: [{name: x, type: shop.order.Nowhere}, {name: y, type: shop.order.Ac}]}",
                "{name: shop.order.Fine, kind: struct, fields: [{name: z, type: \"List<shop.order.Alpha>\"}, {name: w, type: shop.order.Aa}, {name: v, type: shop.order.Aa}]}",
                "{name: shop.order.Aa, kind: newtype, of: shop.order.Ab}",
                "{name: shop.order.Ab, kind: newtype, of: shop.order.Ac}",
                "{name: shop.order.Ac, kind: newtype, of: String}",
            ],
            vec![
                "{name: shop.order.Expr, kind: union, tag: kind, variants: {leaf: Integer, pair: shop.order.Pair}}",
                "{name: shop.order.Pair, kind: struct, fields: [{name: left, type: shop.order.Expr}, {name: right, type: shop.order.Expr}]}",
                "{name: shop.order.Tree, kind: union, tag: kind, variants: {node: shop.order.Node, also: shop.order.Node}}",
                "{name: shop.order.Node, kind: struct, fields: [{name: kids, type: \"List<shop.order.Tree>\"}, {name: flag_3, type: shop.order.State}]}",
                "{name: shop.order.State, kind: enum, variants: [Open, Done]}",
                "{name: shop.order.Self, kind: newtype, of: shop.order.Self}",
                "{name: shop.order.Unit, kind: union, tag: kind, variants: {none: null, more: shop.order.Self}}",
                "{name: shop.order.Stuck, kind: union, tag: kind, variants: {a: shop.order.Self, b: shop.order.Self}}",
            ],
        ];
        for case in cases {
            let declarations: Vec<String> = case.iter().map(|yaml| (*yaml).to_owned()).collect();
            let types = registry(&declarations);
            let found = Inhabitation::of(&types);
            assert_eq!(found.inhabited, rescanned(&types), "{case:#?}");
        }
    }
}

/// The inhabitation check runs once per registry of a model: assembly runs it, and every validator
/// after it reads what assembly found instead of running it again.
#[cfg(test)]
mod type_check_runs_tests {
    use super::*;
    use crate::spec::{RawSpecFile, Specification};
    use std::fmt::Write as _;

    /// Every `.yaml` file of the billing example, as `ess specify validate` reads them.
    fn billing() -> Vec<(Source, RawSpecFile)> {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/billing");
        let mut paths = Vec::new();
        for directory in [root.clone(), root.join("domains")] {
            for entry in std::fs::read_dir(&directory).expect("the example is readable") {
                let path = entry.expect("the example is readable").path();
                if path
                    .extension()
                    .is_some_and(|extension| extension == "yaml")
                {
                    paths.push(path);
                }
            }
        }
        paths.sort();
        paths
            .into_iter()
            .map(|path| {
                let text = std::fs::read_to_string(&path).expect("the file is readable");
                let raw = RawSpecFile::parse(&text).expect("the file is well formed");
                let label = path.strip_prefix(&root).expect("inside the example");
                (Source::new(label.to_string_lossy()), raw)
            })
            .collect()
    }

    /// Assembles `files` and validates the result again, as `ess specify validate` does: the
    /// compiler revalidates the assembled specification before it resolves it.
    fn validated(files: Vec<(Source, RawSpecFile)>) -> TypeCheckWork {
        let (validation, work) = type_check_work(|| {
            Specification::assemble(files)
                .expect("the model assembles")
                .validate()
        });
        assert!(validation.is_empty(), "{validation}");
        work
    }

    #[test]
    fn validating_the_billing_example_checks_each_registry_once() {
        // Two registries: the declared types with every entity's lifecycle enum, which assembly
        // and every validator read, and the declared types alone, which `value_expression` reads.
        // Before each caller ran the check itself: 9 runs, assembly's one and four in each of the
        // two validations (`validate_payloads`, `validate_sets`, `value_expression::validate`,
        // `validate_bindings_after`), the count a profile of `ess` on this example recorded.
        let work = validated(billing());
        assert_eq!(
            work.runs, 2,
            "the type check ran {} times for one model of two registries",
            work.runs
        );
    }

    #[test]
    fn validating_a_model_of_types_alone_checks_it_once() {
        // No entity, so the two registries read the same and one run serves all. Before: 9, as
        // for the billing example, each of those four validators running it at its top.
        let mut text =
            String::from("format: ess/22\nsystem: shop\nversion: v1\ndomain: shop.order\ntypes:\n");
        for index in 0..64 {
            let of = if index == 63 {
                "String".to_owned()
            } else {
                format!("shop.order.Ticket{:02}", index + 1)
            };
            let _ = writeln!(
                text,
                "  - {{name: shop.order.Ticket{index:02}, kind: newtype, of: {of}}}"
            );
        }
        let raw = RawSpecFile::parse(&text).expect("the model is well formed");
        let work = validated(vec![(Source::new("shop.yaml"), raw)]);
        assert_eq!(work.runs, 1, "the type check ran {} times", work.runs);
    }
}
