# Changelog

## [Unreleased]

## [0.99.27] — 2026-12-01

### Added

- A pull request that changes the workspace version runs the synthesis performance lane before it merges, whatever its head branch is named, and `Gate` needs its result. The lane ran on a release candidate only for a `queue/` head, so a release pull request merged green and the tag's release run failed it after the merge. The lane measures against the newest published release merged into the base, so a tag whose release run failed (`0.99.26`) is passed over (`cargo xtask perf releases --published`).

### Changed

- Carries every change of 0.99.26, which was not published because its release run failed the synthesis performance lane: `split_part` and the `when_related` bare-word refusal of `ess/40`, and the synthesis fixes below and under 0.99.26.

### Fixed

- `ess verify conform synthesize` no longer drives a run again with its `Optional` references left out where the caller chose a value for one of them, and writes the same suite. A row-set refusal steering a creator through one chosen input after another drove that run after each, and a downstream specification took 3.6 times as long as on 0.99.25.

Language: 0 general, 0 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.99.26] — 2026-11-30

The tag `0.99.26` was not published: its release run failed the synthesis performance lane, and 0.99.27 carries all of it.

### Added

- Format `ess/40`: a guard reads one part of a text cut at a separator, `split_part(<text>, "<separator>", <position>)`, counted from `1` at the front and `-1` at the back, wherever a function of a fact is read and under `{expr: …}`: `split_part(input.unit_id, ":", 1) != input.plan_id` refuses a unit whose identity names another plan before its first colon. The first and last part are a `String`, any other an `Optional<String>` absent past the parts. Below `ess/40` the call is refused as `unsupported_format_version` naming `ess/40`.
- Format `ess/40`: a `when_related:` predicate refuses a bare word that spells the related row's identity or an input field as `type_mismatch`, naming `input.<field>` to write; it was read as the text it spells. Below `ess/40` the word keeps that reading.
- Synthesis witnesses a guard over one part of a text with a text composed around the value it is compared with, and a decoy holding that value at another part; in a `when_related:` predicate the related row is created under the part the identity holds, and the row the command acts on under an identity holding the separator, so a target reading the whole text or another part fails.
- The generated Rust and Go behaviour decides `split_part` of a `String` with `str::split` and `strings.Split`; a part of a part stays an obligation named by the expression.

### Fixed

- Synthesis decides a `when_related:` predicate that reads the input naming the related row, or the input naming the row the command acts on, on the identities the send carries: an accepting scenario was asserted on an input whose `plan_id` equalled its `unit_id` and then sent naming a plan created under another identity, which the model refuses.
- The generated Rust behaviour of a `when_related:` predicate that reads only the input compiles under `-D warnings`: it tested the related row's presence by binding a row it never read.
- `ess verify conform synthesize` writes the scenarios of a command whose row-set guard sits beside a related row the input names and compares with the input (`when_related: {via: input.guild_id, predicate: {not: {exists: {in: kinds, as: k, that: k.name == input.name}}}}`), choosing the input on the values the arranged row holds, and decides a row-set selector testing `defined(subject.<field>)` on an `Optional` field no step wrote as absent; before, every branch of such a command was refused.
- `ess verify conform synthesize` writes the scenarios a `when_related:` guard comparing a field of the related row with an `Optional` input (`when_related: {via: input.grant_id, predicate: delegate != input.poster}`) had cost: an accepting branch no related row can sit beside is reached with the optional references left out, and a refusal met at the bound of nested own scenarios is not replayed outside it. Under `all: [defined(input.poster), delegate != input.poster]` a row is no longer read as refuting the guard before the input is chosen, so no scenario is sent with an input that selects the refusal.
- `ess verify conform synthesize` sends the input of a scenario beside a row-set refusal naming every related row it arranged: chosen on the values those rows hold, the input could leave an `Optional` reference out (`grant_id` beside `poster-unnamed: all: [defined(grant_id), …]`), and a refusal over the arranged row (`grant-not-active`) was expected where the target answers a later branch.
- `ess verify conform synthesize` keeps an input steered past a `when_subject:` refusal (`to != input.reader`) refuting every input refusal answered before it (`reader != caller.party`): an `exists: false` branch (`unknown-turn`) was sent with the reader the addressed row names in place of the caller's party.
- `ess verify conform synthesize` writes the scenario of a row-set refusal whose selector picks the row the input names by its identity and compares it with a field of the addressed subject that only the command itself writes (`where: {all: [plan_id == input.plan_id, defined(subject.step), exists: {in: steps, as: s, that: {all: [s.name == subject.step, s.terminal == true]}}]}`): the subject is first moved into a step by an earlier send, and the named row is arranged holding that step as the selector requires; before, the refusal had no scenario.
- `ess verify conform synthesize` passes over a related row on which no input can select the branch it arranges for, because a `when_related:` predicate reading no input decides it there, before it searches and decides inputs on that row, and writes the same suite. One command of a downstream specification passes over 4,996 such rows, and its peak memory falls from 2.15 GB to 2.03 GB.

Language: 0 general, 1 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.99.25] — 2026-11-30

### Added

- Format `ess/39`: every guard that reads rows reads the caller as `when_subject:` does. A `when_related:` predicate and each element of its `all:`, a row set's `where:` and `forall:`, and the `where:` of an `instances:` or `affects:` set effect compare `caller.<attribute>` with `==` or `!=` against a field, `when_related: {via: input.parent_id, predicate: account_id != caller.account_id}`. An attribute that an actor able to invoke the command does not declare is refused as `conflicting_declaration` or `undeclared_reference`, the hint naming the actor. A refusal guarded so is decided by the caller and answered `403`. Below `ess/39` each such read is refused as `unsupported_format_version` naming `ess/39`; a model without one keeps its IR bytes (beyond10x/ess#636).
- Synthesis witnesses a caller read in a guard that reads rows with two callers: one opens the row, the other is refused on it, then the roles swap, and a set effect reading the caller changes only the sender's rows. The interpreted target reads the caller in a row set and a set effect (beyond10x/ess#636).
- OpenAPI lists a caller attribute read in a row-set guard or a set effect's `where:` under `x-ess-caller`, as it lists one read in a `when_related:` predicate. The generated Rust and Go behaviour reads the caller in a `when_related:` predicate through the `Context` port; a set effect reading it stays owed by name, and Entity Runtime refuses a row-set guard and a set effect reading it by name (beyond10x/ess#636).
- Format `ess/39`: a view's `filter:` compares a field with `caller.<attribute>` using `==` or `!=`, alone or under `all:` and `any:`, `filter: account_id == caller.account_id`, and answers each reader its own rows. Every actor whose `may` names the view declares the attribute, else `conflicting_declaration` naming the actor; a view no actor may read is refused as `undeclared_reference`. The `ess-http/1` route takes no parameter for the attribute, and OpenAPI lists it under `x-ess-caller`.
- Suite format `ess-conformance/66` and `/67`: a `read_as` step carries `caller`, the attributes of the caller later reads are sent as, and `SemanticViewRequest` carries them to the target. Synthesis reads a view that selects rows by a caller attribute as two callers whose attribute differs, and the interpreted target refuses a read of one without a caller, naming the view and the attribute. The Go and TypeScript runtimes send the caller with each read.
- The generated Rust and Go behaviour decides a row-set guard, `when_related: {entity, where, exists | count | forall}`, over every row the entity's storage port lists, its selector reading the input or the caller: a row of unknown membership is a possible member, and a request the test leaves undecided is refused as undeclared. A command that also addresses an existing row through its input or asks an `external:` branch stays owed by name.
- The generated Rust and Go view query applies a `filter:` comparing a field with `caller.<attribute>`: it reads the attribute of the caller the read is sent as through the `Context` port, once, before the rows, and refuses a read sent as no caller that states it, naming the attribute and the view, as the interpreted target does.

### Fixed

- The `ESS-AUTHOR-042` help and the authoring guide say that a view's `satisfies: defined(<field>)` needs a present mint: `{generated: true}` alone into an `Optional` field lets the implementation leave it absent, on an update as on a creation, and the interpreted target does, so the claim fails there; `{generated: true, present: true}` stamps it. Both recommended `defined(<field>)` for every minted view-row field.

Language: 1 general, 1 one-to-one, 0 part (general share 50%; cumulative 17%).

## [0.99.24] — 2026-11-30

### Added

- `cargo xtask perf synth` measures the wall time, CPU time and peak memory of `ess verify conform synthesize` over the models of `perf/benchmarks.yaml`, `--record` appends the record to `perf/synthesis.jsonl` and `--compare` fails on a regression against an earlier record or a floor release. A performance lane runs it on every release candidate and nightly, and a benchmark input may carry a known regression named by its open story.

### Fixed

- `ess generate synthesize` counts every answer a generated server refuses to start without as a plan obligation, lists it in `PLAN.md` and names it at startup by the same source: a required value the specification leaves to the implementation (`{generated: true}` over a `String`, `Decimal` or enum) as `assigned value: notebook.notes.AddNote/added/sets.text`, a caller attribute a served command reads as `caller attribute: notebook.notes.AddNote/caller.author`, and an external branch as `external branch answer: notebook.notes.AddNote/declined`. The summary said `0 obligation(s)` while the server refused to start, naming only a type (`assigned value: String`) or an attribute (`caller attribute: author`).
- `ess generate synthesize` generates a command that copies a value its branch proves present: an `Optional` input under `when: defined(label)` or in the default beside a refusal of its absence, or a stored `Optional` under `when_subject: {predicate: defined(note)}`, into a field of the present type. The Rust and Go behaviours take the value out of the `Optional`; the command was an obligation named by the read, and a served component accepting it did not start.
- `ess generate synthesize` generates a declared conversion that carries a newtype's representation unchanged into the representation itself or into the `Optional` of it or of another newtype (`from: Label, to: Optional<String>`), and a command whose value crosses a mechanical conversion, a newtype-to-newtype one included. Only the newtype-to-newtype crossing was generated, a command whose value crossed any declared conversion was an obligation, and a served component accepting it did not start.
- `ess specify validate` refuses unquoted text on the right of a comparison that is a call but no function of exactly one fact (`digest != hex(sha256(tuple(route, input.body)))`), in every format, and from `ess/22` a String compared with an operator between facts (`digest != route + input.body`), where each was kept as the text it spells: a name that is no function as `undeclared_reference` naming the functions, anything else as `type_mismatch`; quoted, the text is the literal it spells.
- `ess verify diff --compatibility` classes a newtype that comes to wrap another newtype by the values each revision admits, read through every newtype it wraps, in the new `ess-diff/25`: an alphabet reached through the new base narrows, and is breaking, as the same alphabet written on the type itself; the same values are compatible. It was `changed` and `unknown`, so `--fail-on breaking` passed the narrowing.

Language: 0 general, 0 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.99.23] — 2026-11-29

### Fixed

- `ess verify conform synthesize` answers a creator search the row-set count search asked before under the same arguments from memory, and stops trying count vectors that give rows to a selector another refusal of the branch needs empty once one has failed: a command with several row-set refusals whose filters test that a related row does not exist took time that grew with each such refusal (twice as long per refusal), and every suite keeps its bytes.
- `ess verify conform synthesize` decides a guard over a related row that compares one of its fields with the input naming the row the command acts on (`when_related: {via: input.review_id, predicate: change_id != input.change_id}`) on the identity of the row the scenario is sent naming. It was decided on another value of that input, so a review of another change was taken for one of the change sent: the scenario of a later refusal (`head != input.head`) failed against a target answering the earlier one. Such a branch no arrangement reaches is refused with `ESS-SYNTH-003`, as before 0.99.20.
- `ess verify conform synthesize` settles a field a row copies from a related row at its creation (`sharing: {related: {via: input.workspace_id, field: sharing}}`) from the related row an arranging move points that creation at. The value copied from the row it named before was kept, so a scenario expected `SharedReadOnly` on a lease created on an `Exclusive` workspace and failed against the interpreted target.

Language: 0 general, 0 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.99.22] — 2026-11-29

### Fixed

- `ess verify conform synthesize` arranges a branch over the stored fields of a row whose creating command reads a related row and compares it with two or more of its input fields (`when_related: {via: input.grant_id, predicate: {any: [kind != input.kind, scope != input.scope]}}`). Every input chosen toward the branch was sent against a related row arranged for the plain witness, which held other values, and was dropped, so only the plain row was offered: a refusal when a stored field is defined and differs from the input (`when_subject: {predicate: {all: [defined(ref_id), ref_id != input.ref_id]}}`) behind a refusal over another stored field was refused with `ESS-SYNTH-003`, "no candidate … satisfies … over the rows 1 bounded arrangements left". The related row is searched toward the values the chosen input holds, as a creation the existence family sends was.
- `ess verify conform synthesize` sends the further row an accepting branch is witnessed on, where the command also reads a related row through an Optional input (`when_related: {via: input.delegation, exists: false}`), with that reference left out. It was sent naming a row no step created, so a target answered the `exists: false` branch and failed a scenario that expects the accepting one. Where the reference is required, no further row is sent.

A pinned suite of a model with such a command gains those scenarios when it is synthesized anew; every other suite keeps its bytes.

Language: 0 general, 0 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.99.21] — 2026-11-29

### Fixed

- `ess verify conform synthesize` keeps a row it creates inside a related-row search for every search open around it that the creation cannot meet: the row is kept under the open searches and the caller's scope of the commands its creation can send, and under the rows being arranged that it reaches. It was created again under every such search, so a chain of rows, each naming the one before it, created the same unit once for every row above it, and a model in which such a creation became arrangeable did not finish within 900 s at `--jobs 2`.
- `ess verify conform synthesize` decides each combination of the guard-directed witness search on the search's base input, with only the top-level input fields the combination changes built and read again, and only the guards that combination varies decided. It built and read the whole input for every combination, which for a command with a large input took most of the synthesis.

Every suite keeps its bytes.

Language: 0 general, 0 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.99.20] — 2026-11-29

### Fixed

- `ess validate` refuses a binder in scope as the operand of a text operator (`starts_with`, `ends_with`, `contains`, `equals_ignore_case`, `in_ignore_case`) with `ESS-COMMAND-002`. The operand was read as the literal text of the binder's name, so `forall: {in: paths, as: p, that: input.path starts_with p}` compared with the text "p" and never with the element.
- `ess validate` refuses a Timestamp compared by `==` or `!=` with text that is no RFC 3339 instant with `ESS-COMMAND-002`, as it refused such an ordering. The text was accepted, `now + <a field>` among it, and synthesis sent it as the Timestamp's value, which no target accepts.
- `ess verify conform synthesize` arranges a guard over a row whose creating command copies a field from a related row (`sets: {mode: {related: {via: input.space_id, field: mode}}}`) under a related-row guard. The copied value was never arranged for such a creator, so each branch guarded on the copied field was refused as unarranged.
- `ess verify conform synthesize` arranges a guard comparing a related row's field with an input (`when_related: {via: input.gateway_id, predicate: region_id != input.region_id}`) on the identity the input sends. The related row stored a captured identity that compared with the sent literal as undecided, so the guard's branch was refused and the default's scenario named the wrong row.

A pinned suite of a model with such a branch gains or changes those scenarios when it is synthesized anew; every other suite keeps its bytes.

Language: 0 general, 0 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.99.19] — 2026-11-29

### Fixed

- `ess verify conform synthesize` reads a field a branch writes as `{generated: true, present: true}` as present in a view filter: `defined(<field>)` holds of the row, and every other reading of the field stays undecided. It read the field as absent after the mint, so the branch's scenario required the row in a view filtered on `not defined(<field>)` and out of one filtered on `defined(<field>)`, and a refusal's scenario arranged through that branch snapshotted the row in the first view; every target that mints the value failed them. A view whose filter the mint leaves undecided is not asserted for that row and is named beside the scenario as `ESS-SYNTH-005`.
- `ess verify conform synthesize` checks a step requiring an `exists: false` or `existing_instance:` branch of a command guarded by a related row against the input refusals, in a document from `ess/27`: under the one rule both answer after them. A step sending an identity the target mints where an input refusal compares it with a caller attribute (`scope_id != caller.scope_id`) is refused as `ESS-SYNTH-026`, as its sibling branches are, where it was written and every target answered the caller's refusal. Before `ess/27` those branches answer first and are not checked, as before.
- `ess verify conform synthesize` sends a forced external branch of a command with a `when_subject:` branch for a row no `when_subject_state:` or `when_state_changes:` branch selects first. Such a branch answers before every external one on a row in a state it admits, and the witness search passed it by, so the forced refusal was sent for a row in its creation's state and every target answered the held-state branch. Where no such row can be arranged, the scenario is refused as `ESS-SYNTH-003`.
- `ess verify conform synthesize` decides a guard over one related row that reads the input naming a second related row (`when_related: {via: input.rev_id, predicate: {forall: {in: tools, as: t, that: t != input.tool_id}}}` beside `when_related: {via: input.tool_id, exists: false}`) on the identity that second row is sent under. The first row was arranged for an identity chosen before the second row, and the send then named the second row's own identity, so the default's scenario arranged a list that missed it and every target answered the list refusal.

A pinned suite of a model with such a branch loses or gains those scenarios when it is synthesized anew; every other suite keeps its bytes.

Language: 0 general, 0 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.99.18] — 2026-11-29

### Added

- `ess generate synthesize --target rust --layout crate` reads and writes the crate's own types as JSON without a server: the crate root carries `wire` and `json`, with `decode_<type>` and `encode_<type>` for every declared struct, enum and newtype, the event payload and error codecs, and `decode_entity_<entity>` and `encode_entity_<entity>` for every entity snapshot, whose decoder refuses a value that breaks one of the entity's invariants. A decoder refuses at the key path of the first refusal, in the words the served decoders use. Command and view codecs stay with a server.
- `ess generate synthesize --target rust` emits a struct with a shorthand (`ess/27`) in both layouts instead of refusing it. Its decoder reads the shorthand field's value alone, a number included, as the object holding only that field, refuses any other value at its path in the field's own words, and holds the struct's invariants on either spelling. The encoder writes the object. The `go` and `web` targets still refuse such a struct by name; a model without a shorthand keeps its bytes.
- `--package <name>` names the crate layout's package, and the library its server binaries use; without it the crate is named for the system, as before. `--no-workspace-table` leaves the `[workspace]` table out of its `Cargo.toml`, so the crate can be a member of the consumer's workspace. Both are options of `--layout crate` only: the workspace layout refuses them with exit status 2 and writes nothing. The plan's `scope` records both, and the regenerate command in `PLAN.md` and every file header names them.
- Suite pair `ess-conformance/66` (ordinary) and `/67` (coverage) is open with no construct: every reader (Rust, Go, TypeScript) admits it wherever it admits `/64` and `/65`, and nothing writes it yet.
- Format `ess/38`: a `when_related:` guard may name the row it reads through a member of a struct input, `via: input.settings.primary` with `exists: false` or `predicate:` and as an `all:` element, and a `List<…>` member of references, `via: input.settings.depots, exists: false`, with `{missing: input.settings.depots}` in its payload. Below `ess/38` each is refused as `unsupported_format_version` naming `ess/38`, and a struct value written `{missing: input.a.b}` keeps its meaning; a model without such a path keeps its IR bytes (beyond10x/ess#640).
- Format `ess/38`: `instance:` on `updates:`, `moves:` and `deletes:`, with the `unknown_instance:` and `existing_instance:` branches answering it, may name a member of a struct input, `instance: target.parcel_id`, and `affects: [{each: {in: input.batch.lines, as: line}}]` may walk a `List` member. Below `ess/38` each is refused as `unsupported_format_version` naming `ess/38`; a model without such a path keeps its IR bytes (beyond10x/ess#640).
- Format `ess/38`: synthesis witnesses a `when_related:` guard that names its row through a member of a struct input, `via: input.settings.primary`, an `all:` element and a `List<…>` member with `{missing: …}`: the arranged identity is sent inside the struct, and the interpreted target reads it there. Suites of models without such a path keep their bytes and their suite format (beyond10x/ess#640).
- Format `ess/38`: synthesis witnesses an `instance:` and an `each: {in: …}` that name a member of a struct input: the arranged row, or a fresh identity for `unknown_instance:`, is sent inside the struct, and the suite format is unchanged (beyond10x/ess#640).
- Format `ess/38`: a component may declare `steps:`, the work it starts itself. `{form: level, view, command, actor, every}` runs the command once for each row the view answers, each input read from the row field of its name; `{form: time, command, actor, every}` runs it every period (`PT<seconds>S`). `actor` is optional: unnamed, it is the one system actor of a system-issued command. `validate` refuses an undeclared view, command or actor as `undeclared_reference` with the declared names, an actor whose grant does not name the command or the view as `conflicting_declaration` naming the grant, a missing `view`, `every`, actor or row field as `missing_declaration`, a row field of another type as `type_mismatch`, and `steps` below `ess/38` as `unsupported_format_version`. A model without steps keeps its IR bytes (`docs/design/component-steps.md`).
- The interpreted target runs a component's steps after each command: each time step once per whole period of the scenario's clock, then the level steps in rounds until no level step's view answers a row, a model whose level step never empties its view ending at `STEP_ROUNDS` (64) as an unsupported answer naming the bound and the views; a time step decided with no clock is refused by name.
- `ess verify diff` reports `component/<name>/step-added`, `step-removed` and `step-changed` from `ess-diff/24`; synthesis names a refusal for each step, and every generator target refuses each step as `step_loop_deferred`, naming its form, command and actor.
- `ess specify validate` names a comparison over an `Optional` stored field that a row may hold absent, in a row-set selector `where:` or its `forall:`, a related predicate, a `when_subject:` predicate or an `affects:` filter, with no `defined(<field>)` beside it: against such a row the comparison is unknown and the guard is never decided. The message names the outcome, the field, its entity and the position, and the hint the form `defined(<field>) and <comparison>`, false where the field is absent. From `ess/38` it is refused as `missing_declaration`; below it, it is a warning and the answers and IR bytes do not move. A field every writer sets is not named (`docs/design/cross-record-and-stored-field-guards.md`).
- `ess generate synthesize --target rust` emits a binding whose `on_failure:` selects a policy per refusal of the invoked command (`drop: [...]`, `retry: {outcomes, attempts, final}`, `escalate: {emits, except}`) and a binding with a bounded `retry: {attempts, final}`, where it refused the workspace naming `bindings.<binding>.on_failure` or `bindings.<binding>.on_failure.retry`. The generated dispatch answers each refusal with the policy its outcome selects: a bounded retry counts every attempt of one occurrence against `attempts`, whichever refusal selected it, keeps the count in memory beside the held event, ends at once on a `final:` refusal without escalating, and loses the work at the bound; an escalation is published once. An unmet obligation of the command port selects no policy and propagates out of `pump`; that invocation counts against `attempts`, also when every refusal is `final:`, and the occurrence is held for the next pump only below the bound. Every other failure of an attempt, the first or a held one, is reported out of `pump` and not attempted again: an unmet obligation at the bound, a failed escalation builder, and a failure before the port is invoked, such as an owed transformation or a failed selection. Later occurrences of the binding are still delivered. The count lives in memory only: a restart loses the held occurrence, and `redeliver` starts it at 0. A binding with one universal policy generates the bytes it did. The Go and web targets still refuse both (beyond10x/ess#269, beyond10x/ess#165).
- `ess generate synthesize --target rust` emits a workspace with a command whose outcome declares `one_time_response:`, where it refused the workspace naming `commands.<command>.outcomes.<outcome>.one_time_response`. The command's behaviour stays the implementation obligation it was, and its stub returns `UnmetObligation`, never the value. The plan, for every target, carries the duty in that obligation's contract: one clause on each marked outcome's branch, naming the fields it discloses once and the atomic durable consumption, fresh issuance and no replay the implementation owns. A model without the key generates the bytes and the plan it did. The Go, web and command-line targets still refuse it.

### Changed

- Every `--layout crate` output gains `src/wire.rs` and `src/json.rs`, and `wire` and `json` in `src/lib.rs`. A served crate's `src/server/wire.rs` and `src/server/json.rs` become re-exports of them beside the system event codecs, so every codec keeps its name, signature and `crate::server::wire` path. A crate regenerated from an unchanged model therefore differs from one generated by 0.99.2 in those files and in `src/lib.rs`; a bounded context named `wire` or `json` becomes `wire_domain` or `json_domain` in this layout. The workspace layout's bytes do not move.
- Entity Runtime lowering refuses an `instance:` that names a member of a struct input, which `ess/38` admits, as `AmbiguousInstanceBinding`, naming the member and its outcome, also beside a `when_related:` branch; the lowering reference says so.
- CI and the local gate: every test-running step is killed at its limit and fails naming the step and its time (120 s, 60 s for the doc-test steps, or a measured ceiling for the three steps known to be over 120 s), and prints its ten slowest tests; the nextest profiles `ci` and `slow` kill a test at 60 s and count it failed, except the tests seen over 50 s on CI, which are listed with their measured times and may only be dropped or lowered (story:the-test-step-meets-the-test-budget).
- `ess verify conform synthesize` keeps a strict related-row search's refusal at the rows beside the arranged one for the model, instead of searching it again for every input and every row driven or held. On a specification of 1,074 scenarios synthesis took 72-73 s where 0.99.14 took 91-103 s on the same machine; the suite is byte-identical.
- `ess verify conform synthesize` keeps the rows and creations it made across scenarios and across the syntheses of one model under each caller reading, and keys them only on what a search reads. On a specification of 782 scenarios synthesis took 303-332 s where 0.99.14 took 472 s; the suite is byte-identical.

### Fixed

- The generated Rust `System` takes a binding's escalation obligation only where its pump can call it, so a workspace with a universal `escalate` on a command that declares no refusal, or a policy selected per refusal where no refusal selects `escalate`, builds under `-D warnings` instead of failing with "field `obligations` is never read". The escalation stays an obligation of the plan, its trait and stub are still generated, and `System::new` takes no `obligations` argument when nothing else is owed. Every other workspace generates the bytes it did.
- `ess verify conform synthesize` checks the order of a view that ranks the rows under one parent where the creating command refuses a missing parent (`when_related: {via: input.<parent>, exists: false}`): the further row goes under the parent the scenario already holds, so the scenario expects `counts` and `ranked`. Where a second row under one parent truly cannot be arranged, ESS-SYNTH-014 stands beside the scenario ("has a scenario … without its order of `<view>`") and names the branch that refuses the second row, not "no declared move reaches it" (beyond10x/ess#795).
- `ess verify conform synthesize` builds the follow-up cells of a one-time response in a model where a command reads its caller from what the synthesis already searched and arranged: the two caller readings those cells fall back to keep their memory across cells, where each cell searched and arranged every row again. A model with one caller-reading command beside a one-time response ran past half an hour where the same model without the read took minutes; the suite is unchanged.
- The hint of `ESS-COMMAND-005` for a related row with no `exists: false` branch names the command's declared inputs where its `via:` names no input of the command (a member of a struct input, `via: input.<a>.<b>`), where it named `when_related: {via: input.<a>.<b>, exists: false}`, a branch `ESS-COMMAND-001` refuses. Where the `via:` is an input, the hint is unchanged.
- `ess generate synthesize --target rust` and `--target web` emit a binding whose mapping copies a required event member into a command input of type `Optional` of the same type (a `String`, a scalar, a newtype identifier or a struct) and passes it as `Some(event.<member>.clone())`, as the Go target wraps it; both refused the whole workspace with "emits a plain clone of `<T>` for `<input>` of type `Optional<T>`". A newtype copied into an `Optional` of another newtype is still refused by validation as `type_mismatch`, and a copy that adds more than one `Optional` level by both targets.
- `ess generate synthesize --target rust` and `--target go` select by an enum member the way the predicate compares it, by the variant's name: Rust printed the variant's internal record and the generated crate failed to build while the plan said generated, and Go compared the variant's wire spelling, so a variant declaring a wire spelling was never selected.

A pinned consumer opts into format `ess/38` and `ess-diff/24` by naming them; a model that uses none of what they add keeps its IR bytes, and the synthesis speed-ups of this release keep every suite byte for byte.

Language: 0 general, 3 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.99.17] — 2026-11-28

0.99.16 was tagged and not published: its release gate failed on two tests that pin the synthesis refusal catalogue, not on a change of behaviour. 0.99.17 carries every change of the 0.99.16 and 0.99.15 sections below: a step whose guard compares a minted identity with a literal of the suite is refused as `ESS-SYNTH-026`, not `ESS-SYNTH-019`, and a coverage suite holding that code is written at `ess-conformance/65`.

### Fixed

- The test that holds the `ESS-SYNTH` catalogue to its last code counts to `ESS-SYNTH-026`, and the pinned digest of the browser coverage reader `admission.js` is the one `ESS-SYNTH-026` gives it. Neither changes what `ess` does; 0.99.16's release gate stopped on both.

## [0.99.16] — 2026-11-28

0.99.15 was tagged and not published: its release gate failed. 0.99.16 carries every change of the 0.99.15 section below, with the refusal code changed as follows.

### Fixed

- `ess verify conform synthesize` refuses a step whose guard compares an identity the target mints while the scenario runs with a literal of the suite as `ESS-SYNTH-026`, a code of its own. 0.99.15 refused such a step as `ESS-SYNTH-019`, whose help says there is nothing to change in the specification and that the refusal is a defect in ess to report; it is neither. The refusal names the branch that answers first, its guard, and the inputs sent as a minted identity (`tenant_id: <minted identity>`). Its help names what the author can do: cover the branch with an authored scenario (`ess-scenario/5`) that arranges the row with `setup:` under an identity the file states, or let the creating command take the identity as an input rather than minting it. `ESS-SYNTH-019` stays the alarm for a step the precedence order contradicts over the literals alone.

A coverage suite whose inventory holds `ESS-SYNTH-026` is written at `ess-conformance/65`, as one holding `ESS-SYNTH-025` is, and the Rust, Go, TypeScript and browser readers refuse the code under a lower major. A suite without it keeps its format and bytes.

## [0.99.15] — 2026-11-28

### Fixed

- `ess verify conform synthesize` no longer writes a scenario that compares an identity the target mints while the scenario runs with a literal of the suite. A step's caller values are literals (`docs/design/caller-values.md`), so a guard such as `tenant_id != caller.tenant_id` refuses every input sent as a created row's minted identity, and a scenario expecting the command to accept that input failed against the model itself (`ESS-CF-OUTCOME`, observed the caller's refusal). The same holds for a related-row guard comparing a stored field the row's creation wrote from a literal with such an input (`area_id != input.area_id`), and for a stored list of literals that does not hold an identity a creation was sent (`not: {exists: {in: sites, …}}`). Each such scenario, and every scenario arranging through such a step, is withdrawn and refused as `ESS-SYNTH-019` (precedence contradicted), naming the branch that answers first; the input reads `<minted identity>`.
- `ess verify conform synthesize` writes the scenarios of a command that reads a row through a stored reference where the act that stored the reference relates that row to its other inputs, when the row arranged for it holds what they name. Since 0.99.4 synthesis refused every such rewrite (`ESS-SYNTH-003`, "relates the row `input.<x>` names to another of its inputs before storing it"), also where a party guard such as `all: [party_a != input.from, party_b != input.from]` was decided not to hold over a row the caller created with `party_a: {caller: party}` and a send from that party. The rewrite is still refused wherever such a guard holds or is undecided over the row, such as a slot the arranged row does not list or a state the creating act refuses.

A pinned suite of a model with a minted-identity guard loses those scenarios when it is synthesized again, and one with a decided relating guard gains its scenarios. The fix changes no format key.

## [0.99.14] — 2026-11-28

### Fixed

- `ess verify conform synthesize` writes a one-time disclosure cell only for a command or view that can observe the value: the origin's own command, a command a binding runs on an event the origin emits, a command naming an entity the origin writes (its subject, a related row it reads, a selection or an `affects:` entry), and a view projecting such an entity or reading one through a reference. Every other command and view got one cell per marked field and caller, written or refused, and on a model with many unrelated commands the synthesis did not finish; such a suite now holds fewer disclosure scenarios and refusals. The rule is in `docs/design/one-time-response-values.md`, "Which follow-ups can observe a value".

A pinned suite of a model with `one_time_response` moves when it is synthesized again. The fix changes no format key.

## [0.99.13] — 2026-11-28

### Fixed

- `ess verify conform synthesize` arranges a creation that reads two related rows, such as a grant and the action class it names, once for the inputs a search tries that differ only in fields the creating command copies into the row and reads nowhere. Each such input was arranged afresh as the creator's own scenario, and a reduced model where other commands decide on fields of the created row took 585 s to synthesize (beyond 600 s on 0.99.11); it takes 378 s, and writes the same suite. Those fields are left out of what the arrangement is remembered by and sent as chosen.
- `ess verify conform synthesize` decides once per synthesis whether a row arranged beside a creating command leaves the branch under test to answer an input, and arranges such a creator once for choices differing only in the identities of the rows it reads, which it names itself. Since 0.99.8 a creator reading four rows beside a row-set refusal was arranged again for every run needing one of its rows, and every row beside it was checked again for every input tried: a model set of 1,074 scenarios took 263 s to synthesize (47 s on 0.99.7); it takes 93 s, and writes the same suite.

The fix changes no format key.

## [0.99.12] — 2026-11-28

### Fixed

- `ess ui test` finds every section of a page in the terminal when a row holds text wider than 273 columns, such as a host slot's `<host>: <reason>` label with a long `reason`. Since 0.99.8 the headless screen widens until no row is cut, up to 2,000 columns at 240 lines, and it was read from the test backend, which places cells by positions that wrap past 65,535 cells: its lower lines were drawn over its upper ones, and a test failed with "section X is not drawn" or read another section's text. The screen is read from the frame it was drawn into, and so is the one frame a generated terminal app prints at a given size.
- `ess ui test` answers a collection whose read has `paging: server` and a `pager` naming no `size` param, or a `size` param whose state holds nothing, with pages of 25 rows, the size the generated React project's fixture adapter answers with, and counts its pages at 25. Since 0.99.8 the terminal drew every row the fixture holds while its footer counted pages of 10, so the sections below could fall off the headless screen.

The fix changes no format key.

## [0.99.11] — 2026-11-28

### Fixed

- `ess verify conform synthesize` sends the scenarios of a `when_related:` guard on a row that no `when_subject:` refusal answered before it selects. On a command such as one refusing `kind == Fixed` on the addressed row before reading the row `input.by` names, the accepting branch and the `exists: false` refusal were sent a row the subject refusal answered for, so the scenario expected what the model does not oblige. The same held where the related row is arranged through the subject's stored link, beside a second refusal such as `kind != Worker`, since 0.99.7. Where no arranged row escapes every such refusal, the branch is refused by name rather than written.
- `ess verify conform synthesize` sends a step of an arrangement that drives a row through a command reading a related row (`when_related: {via: input.by, exists: false}`) with an identity a row carries. A held state reached through such a command, and a row placed for a kept reference's check on a command reading several related rows, were sent identities no row carried, and the step was refused.
- `ess verify conform synthesize` expects a value a branch copies from a related row (`{related: {via: input.sample_id, field: text}}`) beside a row-set guard to be the value of the row the command is sent. It expected the value of another row of that entity, created earlier in the scenario.

A pinned suite of such a model moves when it is synthesized again. The fix changes no format key.

## [0.99.10] — 2026-11-28

### Fixed

- `ess generate ui --target react` writes a fixture view with no rows as `rows: []` in `src/fixtures.ts`. It wrote `rows: [ , ]`, an array of one `undefined` that `tsc` refused with TS2322 once for each such view, so the generated project did not type-check.

The fix changes no format key.

## [0.99.9] — 2026-11-27

### Fixed

- `ess verify conform synthesize` writes the suites 0.99.8 writes with less than half its work and a third of its memory where it drives a creating branch beside a row-set refusal, as 0.99.8 began to do. A specification of 565 scenarios took 158–245 s and 17.2 GB with 0.99.8 and takes 59 s and 6.0 GB on the same machine. Synthesis keeps each answer under a key naming everything the answer reads, and wrote that key out in full for every question it asked: the actor of every granted command, every row held for the runs advancing it and every step of every arrangement the key named. A key is now a 128-bit digest of that text, and each of those parts is rendered once and named by its own digest after that. The arrangements synthesis keeps share their steps until one of them is changed, the rows a search reached are shared with its memory rather than copied after each depth, and the commands that change an entity are read from an index kept per model. Every suite is byte for byte the one 0.99.8 writes.

The fix changes no format key.

## [0.99.8] — 2026-11-26

### Fixed

- `ess verify conform synthesize` sends an identity no row carries in the `unknown_instance:` scenario of a command whose `when_related:` guards read the row its own input addresses, such as `when_related: {via: input.item_id, predicate: owner_id != input.owner_id}` beside `moves:` with `instance: item_id`. The scenario sent the row arranged for the predicate refusal and expected the unknown-instance answer, so `ess verify conform run --target interpreted` failed it with that refusal and `ess verify conform mutate` refused with `ESS-MUTATE-001`; every release from 0.63.0 to 0.99.7 carries it. The second send naming a missing related row is left out for such a command, here and in the held-state refusal's scenario, since that row is the addressed record, whose absence `unknown_instance:` answers. Where such a command also reads a row of another entity through its input, a related-guard branch's scenario set up the addressed row twice, once as the subject and once as the related row, and sent the related one, so a refusal over the other row (`when_related: {via: input.owner_id, predicate: active == false}`) was answered by the predicate over the addressed row; a branch arranged around the other row below a predicate over the addressed row is now refused `ESS-SYNTH-008`, as it is where the command reads the addressed row alone, and a branch arranged around the addressed row, or with no such predicate declared before it, keeps its scenario. A pinned suite of such a model moves when it is synthesized again. Validation still requires an `exists: false` branch over that row, which `unknown_instance:` answers first; this release does not change that.
- `ess verify conform run --target process` ends by the first of two ending signals sent in quick succession, as it documents. A SIGINT followed at once by a SIGTERM while `ess` waited for the target's handshake could end it by SIGTERM: every thread of `ess` took those signals, so their handlers could run on two threads at once, and the SIGTERM's recorded first when the SIGINT's thread was preempted. Only the thread that watches for SIGINT, SIGTERM and SIGHUP takes them, so they are handled one at a time in the order the kernel delivers them. `ess-cli` depends on the `nix` crate for that, which offers the thread's signal mask without `unsafe`.

The fix changes no format key.

The entries below shipped in 0.99.8 through its merge of `main` and were listed here on 2026-11-28; until then they stood under `[Unreleased]`.

### Added

- An `ess-http/1` binding declares how a caller authenticates: `authentication: {schemes: {<name>: {kind: bearer | basic | api_key | mutual_tls, …}}, required: [<name>, …]}`, a `basic` scheme with its `realm` and an `api_key` with `in` (`header`, `query` or `cookie`) and `name`, and a route's own `authentication: [<name>, …]` in place of `required`, any one scheme sufficing, `[]` for an open route. `refusals:` takes `unauthenticated` with a `4xx`, a `401` with its `WWW-Authenticate` challenge. `ess specify http compile` writes `authentication` after `servers` and a route's after its `operation_id`, and a binding without them keeps its compiled bytes. The new code `ESS-HTTP-037` refuses an unknown kind (`oauth2` and `open_id_connect` not yet admitted), a key the kind does not take or one it requires missing, a scheme name that is not a token, a list naming an undeclared scheme, a scheme no route requires, `authentication` over a specification without an actor, and a route whose schemes have no challenge without a `refusals.unauthenticated`; a refinement that changes what a route requires is `ESS-HTTP-012`. In the `ess-http` library `RefusalKey` has a variant `Unauthenticated`, `HttpSpec` and `RouteSpec` a field `authentication`, and `Authentication`, `Scheme`, `HttpIr::authentication` and `HttpIr::required_schemes` are new (beyond10x/ess#681).
- The Rust server `ess generate synthesize --target rust --http` checks a route's schemes before its grant: a call its realization authenticated as no actor, or one that carries no credential where any of the route's schemes puts it (exactly one `Authorization` header under the scheme with a token68, a header or a cookie of the key's name), is answered `401` with `{"refused":"unauthenticated"}` and one `WWW-Authenticate` per `bearer` or `basic` scheme, or with the declared `refusals.unauthenticated`, and runs nothing; no answer echoes the credential. A route requiring only API keys in the query string is refused at synthesis, since no credential is read from the query. A binding without `authentication` generates the server source it did (beyond10x/ess#681).
- The Go server `ess generate synthesize --target go --http` answers a call on a route that requires a scheme as the Rust server does: the same check before the grant, the same `401` status, body and `WWW-Authenticate` challenges or declared `refusals.unauthenticated`, and nothing run; a binding without `authentication` generates the server source it did (beyond10x/ess#681).
- The OpenAPI document of a binding that declares `authentication` writes `components.securitySchemes` with the schemes its routes require (`bearer` and `basic` as `type: http`, `api_key` as `type: apiKey` with `in` and `name`, `mutual_tls` as `type: mutualTLS`), on each routed operation `security` with one requirement per scheme in route order or `[]` for an open route, and on a guarded operation the `unauthenticated` answer: `401` with `WWW-Authenticate` naming each challenge, or the declared override. A binding without `authentication` projects the document it did (beyond10x/ess#681).
- `ess generate ui --target react|tui --http <binding>` carries each answer the binding declares other than ESS's own into the route table: a view's `array` or `single` body, the member it is wrapped in and its `empty` status, and per command outcome its status, body form, member, error and `encoding: text`. Both runtimes read them: a `204` with no body as accepted, a bare or wrapped response as the value, an `{<member>: error}` body as that error's refusal, a `single` view's empty status as no rows. A command outcome answered with a redirect is refused, since a generated UI follows none. A binding that declares no answer generates the bytes it did (beyond10x/ess#723).
- An `ess-ui/1` action's `bind` value may be a YAML list of expressions, sent by React and the terminal as one list input of their values (`bind: {ids: [row.id]}`); a list anywhere else an expression is expected is still refused by path (beyond10x/ess#723).
- Inside an `ess-ui/1` action that declares `loads`, `loads.<field>` reads that field of the first row the read answers, in `bind`, `checked` and `visible`: React and the terminal read it through their read cache when they draw the action, draw the action disabled with the field absent until a row answers (the terminal puts `·` where its key goes, and the key runs nothing), and read it again after a command, so a toggle bound `not loads.<field>` shows the loaded state and `toggle_state_unknown` no longer fires for it; `ess ui check` refuses `loads.` anywhere else under `expr_paths`, and with `--model` holds `<field>` to the view's fields under `row_fields` (beyond10x/ess#723).
- An `ess-ui/1` chart's `x` and each `series` entry may be written as a column field, `{field, label, as, unit}`: React and the terminal title the axis and the series with `label` and draw each tick in its `as`, in the chart and its table; a bare name generates what it did (beyond10x/ess#723).
- An `ess-ui/1` chart takes the collection's `sort: {by, dir}`: React, the terminal and the table a chart degrades to draw its rows in that order after every live effect and `reads.filter`, where an `insert_or_patch` or `insert_top` row was drawn first; a chart without `sort` draws what it drew, `allowed` and `mode` are refused on a chart by path, and `ess ui check --model` reports a `sort.by` that is no row field under `row_fields` (beyond10x/ess#723).
- `ess-ui/1` icon names are one closed list in the schema (`icon.icons`), each drawn by React and the terminal as a glyph of its own; `ess ui check` warns `icon_names` for another name, which is drawn as its label. An action takes `icon:` (alone with `as: icon`, else before the label) and `tone:` with the button's emphasis words (beyond10x/ess#723).
- An `ess-ui/1` read param, overlay or navigation param and `bind` entry may be written `{value: <expr>, when: <expr>}`: React and the terminal send it only while `when` is truthy and leave it out otherwise, so a toggle that is off sends no `only_open=false`. `ess ui check` checks both expressions, refuses another key of the mapping, and with `--model` refuses `when` on a parameter the view requires or a required command input (beyond10x/ess#723).
- The generated React runtime's `setAuthorization(value, renew?)` takes an optional `renew`: a read or a command answered `401` awaits it once, shared by every request answered `401` meanwhile, and is sent once more with the value it returns. A second `401` or no value stays the answer (beyond10x/ess#723).
- `ess specify vendor --from <key=path> --service <key=path> --type <name> --into <domain> --out <file> --conformances <file>` writes a consumer's copy of another specification's type, with every type it reaches, as a source file of the consumer's, and the composition `services:` and `conformances:` entries that prove it against the pinned owner; `--check` exits 1 naming each copy the owner has changed since (beyond10x/ess#663).

### Changed

- The terminal reads a display, `visible` or `checked` expression joined with `and`, `or`, `not`, `in` or parentheses with the grammar React reads, where it split it at its first `==`, so `state.a == on and state.b == off` with both true hid the section; a string that reads no path is still literal text (beyond10x/ess#723).
- The terminal draws no header action whose `visible:` is false, as its palette already offered none, and reads `selection.<field>` in a bulk action as the list of that field over the selected rows, where it sent the text `selection.id` (beyond10x/ess#722).
- A generated UI reads a command answered `401` as not signed in (`not_granted` with no actor), whatever its body, in `ess_ui::binding::classify` and the React port, where it read it as no answer from the server (beyond10x/ess#723).
- The terminal draws a collection's `item` nodes on every row's line, after its cells, as React draws them in every row, where it drew only the cursor row's on a line below the rows; `ess ui test` reads each at `…/rows/<key>/item/<name>` and a node of a widget instance's body at `…/item/<name>/body/<node>`, the paths React draws them at (beyond10x/ess#722).
- The terminal drives the first named collection in a section record's `item` as it drives a section's own: a cursor, row actions and row regions at `…/sections/<s>/item/<name>/rows/<key>`, the paths React draws them at, so `ess ui test` reads and drives its rows (`expect rows`, `select`, `act`) in both renderers where it refused every step there, and refuses `mark`, `move` and `page` there in both (beyond10x/ess#722).

### Fixed

- `ess ui test` answers the rows a test declares under `fixtures.views` as written, chosen by `by_params` only, in the terminal as the Playwright routes already did: a child list read with its parent's `id` keeps the rows that carry an `id` of their own, where the terminal dropped every row whose field of a param's name differed. A document's own fixtures still narrow by such fields in both renderers.
- `ess ui test` runs `act` on every action the terminal draws: an overlay's action of every kind and body (the first one on its hint line was never found inside the border), a button in a row's `item` or a section's `children`, an action of a row's `expand` (it passed and sent nothing) and a collection's own `actions`, which the terminal now draws and keys, in a section and in an overlay. The terminal records the key it offers each action under at the action's path, and the step presses it; `Region` in `ess-ui-tui` has a new field `key` (beyond10x/ess#722).
- `ess ui test` reads and drives the rows of an overlay's collection (`expect rows`, `select`, `mark`, `act` at a row action), reads a form's `result` and a board's placed widget at `<board>/rows/<widget>`, the paths the generated React project draws them at, and grows its headless screen past 160 cells until no row or column is cut, so the last column of a wide table is read (beyond10x/ess#722).
- The terminal pages a server-paged collection with a `pager` through the states its params bind: it shows the size its size state holds (else the first of `sizes`), `n`, `p` and the `page` step of `ess ui test` write the page state, so the read and an action binding it are sent with that page, and a change to another param of the read returns it to page 1; the fixture adapter answers such a read with the slice the pager's params name. In the `ess-ui-tui` library `ReadRequest` has a new field `pager` of the new type `PagerParams` (beyond10x/ess#722).
- `ess verify conform synthesize` arranges a row through a creating command that refuses both a missing related row its input names (`when_related: {via: input.<field>, exists: false}`) and a row set over the rows it creates, such as a name already taken (`when_related: {entity: <created>, where: name == input.name, exists: true}`). The row-set refusal was counted as answering every input, so the creating branch was never sent to arrange a row: the row-set refusal was refused `ESS-SYNTH-001`, and every later command acting on such a row `ESS-SYNTH-004` ("which no input reaches"). On a three-command model 4 scenarios and 4 refusals become 8 scenarios and none. A row-set refusal that holds where its selector selects no row (`exists: false`) still answers such a run.
- `ess verify conform synthesize` no longer writes three kinds of scenario that `ess verify conform run --target interpreted` fails. From `ess/27`, a missing row the command addresses is answered by that row's existence before any related row is read: such a row is no longer sent missing beside another missing related row, and an `exists: false` branch over it (`when_related: {via: input.<id>}` on the identity the command updates or moves) is refused as never reached, with its own help line, where it was refused `ESS-SYNTH-008` or, beside a row set, written and failed. The one-time disclosure scenarios are held to the row sets their sends read, as every other scenario is; one that a row set answers otherwise is no longer written. No repository model's suite moves.
- `ess verify conform synthesize` arranges a command whose `when:` guards hold a scope to which Optional references it is sent (`{all: [scope == Account, {formation_id: {defined: true}}]}`) before `when_related: {via: input.<reference>}` guards over the same references. A send an earlier `when:` refusal answers is no longer written into an `exists: false` scenario expecting the missing row, and a branch no arrangement with a row for every reference reaches is sent with every Optional reference left out, which reads no row, as the interpreter reads an absent Optional reference; it was refused `ESS-SYNTH-003`.

## [0.99.7] — 2026-11-26

### Fixed

- `ess verify conform synthesize` writes the scenarios of a command whose `when_subject:` refusal compares the row's stored link with an input, such as `store_id != input.store_id`, beside `when_related:` guards reading the row that input names. It sends the row the subject is linked to, also where the link is copied from another row (`{related: {via: input.cart_id, field: store_id}}`) and where the command reads a second row beside it. 0.99.4 to 0.99.6 refused these branches with "no candidate of the 0 tried", including the accepting one; 0.99.1 to 0.99.3 wrote them with another row, and they failed against their own model. A command reading the row through the stored link (`via: store_id`) beside such a refusal is now sent the linked row in the compared input; it was sent a placeholder, so the refusal answered. A pinned suite of such a model moves when it is synthesized again.

The fix changes no format key.

## [0.99.6] — 2026-11-26

### Fixed

- `ess verify conform synthesize` keeps an input's `example:` at every leaf no decision tells apart when a scenario's setup updates an existing row with a further witness. This applies to a command that compares the row with its input, such as `rev != input.base_rev`. Such a setup sent the whole further witness, so a leaf another command reads only through `defined(…)` carried the type placeholder (`prefs.note-1`) where the example holds a value. The rule of 0.99.0 covered further creations only, and this setup path has sent the placeholder since 0.37.0. A pinned suite of such a model moves when it is synthesized again.
- `ess verify conform synthesize` no longer says a branch "has no scenario" when it cannot arrange one row of the branch's related-guard boundary, such as a disjunct held with every other refuted. The suite holds that scenario. The `ESS-SYNTH-003` refusal now reads "has a scenario `<id>` that leaves a row of its related guard unwitnessed" and is marked as standing beside the scenario. It said "has no scenario" since 0.42.0 at least. Code and scenario id are unchanged, and no suite moves.

Neither fix changes a format key.

## [0.99.5] — 2026-11-25

### Fixed

- `ess verify conform synthesize` writes the caller-swapped half of an `invariant-wrapped` scenario at a view so that it selects its row by the view's identity field, as the first half does. Where the first half sent an identity as the literal of its own field name and the model has an identity input typed `String`, the swapped half named its witness row by a column `<identity>-<n>`, selected no row, and `ess verify conform run --target interpreted` failed the scenario with no reason printed; every release from 0.63.0 to 0.99.4 carries it. A pinned suite of such a model moves when it is synthesized again: the swapped half's selector names the identity field.
- `ess verify conform synthesize` tries each input once when it searches a row for the setup of a creating command sent field values of its own, where it tried every candidate that those values made equal again, on every row. On one reported model synthesis took 53 s and takes 18 s with one job, and 57 s and 17 s with eight. Such setups have been slow since 0.99.0, when they first took field values; 0.98.2 took 6 s. No suite's bytes change.

Neither fix changes a format key.

## [0.99.4] — 2026-11-25

### Fixed

- `ess verify conform synthesize` sends an input's `example:` on a further instance also at a leaf the command stores into a field that another command's guard reads only for presence (`defined(…)`), as it does for a leaf the command's own guard reads only for presence. Releases 0.99.0 to 0.99.3 sent the example at every other leaf of such an input and the type placeholder (`<path>-<n>`) at that one; before 0.99.0 the whole input was placeholders. The leaf keeps the further witness where the example leaves it out and the witness holds it, or the reverse. A pinned suite of such a model moves when it is synthesized again: a further instance sends the example at a leaf only presence reads touch.
- `ess verify conform synthesize` no longer writes scenarios that their own model refuses in two guard shapes, which `ess verify conform run --target interpreted` reported as failed: 25 of 201 scenarios of one reported model failed, none fails after the fix. A command whose `when_subject:` refusal compares the row's stored link with an input, such as `account_id != input.account_id`, beside `when_related:` guards reading the row that input or another input names, got its later branches sent a row other than the linked one, so the link refusal answered instead; this part is older than 0.97.4, every release from 0.97.4 to 0.99.3 carries it, and these branches are now refused by synthesis. A command reading a related row through a stored field of its subject, whose creating command relates the row it stores to another of its inputs, such as a clerk's desk compared with the desk sent, got scenarios whose setup creation its own guards refuse; this part is in every release from 0.98.0 to 0.99.3, and these scenarios are now refused by synthesis, as on 0.97.4. A pinned suite of such a model moves when it is synthesized again: scenarios whose setup the model itself refused are no longer written, and the refusals stand in their place.

Neither fix changes a format key.

## [0.99.3] — 2026-11-25

### Fixed

- `ess verify conform synthesize` builds the setup of a creating command that reads several related rows once for each set of field values and rows it is asked with, not once for every scenario that asks. Releases 0.99.0 to 0.99.2 rebuilt it for every scenario needing such a row with field values of its own: on a model of two domains and about 200 scenarios whose creating command many other commands read, synthesis took 196 s and takes 59 s, about three times faster, with one job and with eight. Synthesis of such a model is still slower than on 0.98.2, which took 6 s; the rest is tracked. No suite's bytes and no format key change.

## [0.99.2] — 2026-11-25

### Fixed

- An overlay's `params:` are values its opener passes, and are now read where the opener stands. Releases 0.96.0 to 0.99.1 carry the regression: `ess ui check` judged them inside the overlay, against its own params, so an overlay opened from another could not pass that overlay's `params.<name>` on (`expr_paths`). The check now holds each such value at every action of the page that opens the overlay and names the one that lacks it. The terminal renderer and the generated React app sent such a value empty and now send the opener's; an action of an open overlay in the terminal also reads that overlay's params in its `bind`, as React does.
- A command whose refusal walks an input list with `exists` or `forall` has its accepting scenario sent a non-empty list again, as up to 0.94.0. Releases 0.95.0 to 0.99.1 carry the regression: the refusal's witness list holds its deciding element neither first nor last since 0.95.0 (beyond10x/ess#240, correction 1), so the `trimmed` near-miss the accepting branch is sent (`{kind: "  "}` in an element, `docs/design/value-expressions.md` § E10) landed on another element, still selected the refusal and was dropped, and a target refusing every non-empty list of such an input passed the whole suite. The near-miss now goes onto the deciding element, the elements beside it kept, so the accepting scenario sends a list of several elements none of which meets the quantifier; the refusal's own `trimmed` witnesses (the literal between `\v\f` and `\r\n`) go onto the deciding element too, so a target trimming only spaces and tabs fails again. Suites of models with a quantifier over an input list gain these steps, so their pinned suites move.

## [0.99.1] — 2026-11-24

### Fixed

- `ess verify conform synthesize` witnesses a row-set guard that selects rows by a literal identity and by membership in an input list, such as `code == "classics"` beside `exists: {in: input.genres, as: g, that: code == g}`, where every branch of the command was refused `ESS-SYNTH-001` as selecting rows by no equality with the input. From `ess/23` such a membership counts as that equality with each element sent, and a branch that needs the literal's row is sent a list holding it. Suites without such a selector keep their bytes.
- A command with a refusal over a list of references and a `when_subject:` refusal on a stored field that no command writes to the value it needs got a scenario expecting that refusal on a row the creating command stored, and so did each one-time disclosure cell that sends it; the scenario failed on every target. Synthesis now arranges such a refusal on a row that holds its guard, and refuses it and its disclosure cells (`ESS-SYNTH-003`) naming the stored field where no row does.
- A command a system actor issues with an `external:` branch narrowed by `when_subject:` and answered only for some value of an input, through a `when:` beside it, an `input.` read inside its predicate or a sibling declared before it that takes the other values, got a scenario awaiting the command with no `input`; a correct target issuing it with another value took a sibling, and the scenario failed with `ESS-CF-OUTCOME`. The await now states each input those guards read at the value synthesis sent. Suites without such a branch keep their bytes.

## [0.99.0] — 2026-11-24

### Added

- An `ess-http/1` view route answering `rows` or `array` may declare `representations: [{query: {<parameter>: <value>}, encoding: {csv: {separator, header}}, headers}]`: the same rows as CSV when the query holds that value, `separator` `","` (the default), `";"` or a tab, `header` `true` by default, and literal headers only (`ESS-HTTP-026`). `ess specify http compile` writes them into `ess-http-ir/1` in the order written, each default omitted, and a binding without them keeps its compiled bytes. The new code `ESS-HTTP-035` refuses them on a command, a `single` view or a paged view, an empty list, a `query` of other than one parameter, two parameter names or one value twice, a view parameter or path variable as the parameter, a name or value outside RFC 3986 `unreserved`, another separator and a view field without a flat spelling; a refinement that changes them is `ESS-HTTP-012`. In the `ess-http` library `Route` has a new field `representations` and `RouteSpec` a new field `representations` (beyond10x/ess#753).
- The OpenAPI document publishes a view route's representations: an optional `in: query` selector parameter whose `enum` holds each value, `text/csv` as a `string` beside the JSON answer at `200`, described with how a text cell is written, `x-ess-representations` naming each one's selector, media type, separator, header line and columns, and each declared header described with the value that selects it, and the route's `refusals.malformed`, which a selector value no representation names gets, among its answers; a binding without representations keeps its document bytes (beyond10x/ess#753).
- Both generated servers, `ess generate synthesize --target rust --http` and `--target go --http`, answer a view route's representation when its query value selects it: the rows the JSON answer gives, as `text/csv; charset=utf-8` with the declared separator, header line and headers, CRLF line ends, an absent value an empty field and RFC 4180 quoting, a text cell (a `String` or a newtype of one) opening with `=`, `+`, `-`, `@`, a tab or a CR written behind `'` so a spreadsheet does not read it as a formula; a value no representation names, or the selector given twice, is `malformed`, and the view's own query parameters keep their reading. A binding without representations generates the server source it did (beyond10x/ess#753).
- An `ess-http/1` route's body may hold what a bare form answers under one named member: `{<member>: single}` and `{<member>: array}` on a view, `{<member>: response}` and `{<member>: response.<field>}` on a command outcome, each refused wherever its bare form is, and an empty member or `encoding: text` beside one with `ESS-HTTP-024`; `{rows: array}` on a view that is not paged compiles to the bytes `rows` does, and a binding without a wrapped form keeps its compiled bytes. In the `ess-http` library a view route's `body` is a `ViewAnswer` (`form`, `member`) and `Body` has a variant `Wrapped` (beyond10x/ess#755).
- The OpenAPI document and both generated servers write a wrapped answer: an object whose one required member holds the bare form's schema, and `{"<member>": …}` around the bytes the bare form answers, the empty answer of a wrapped `single` unwrapped as `empty` declares it; a binding without a wrapped form generates the bytes it did (beyond10x/ess#755).
- An `ess-http/1` path segment carries a `Boolean`, `Decimal`, `Timestamp`, `Duration` or `Uuid` source, or an unconstrained newtype of one, beside `String`, `Integer` and enums: OpenAPI writes the field's schema for the path parameter, and both generated servers read the segment as they read a `query` value and answer one their decoder refuses `malformed`. `Bytes`, `Binary64` and `Json` stay refused with `ESS-HTTP-009`, whose text names the admitted set (beyond10x/ess#755).
- An `ess-http/1` command route may declare `request: {unknown: ignore}` beside a `json` body, written with `encoding: json` or without it: `ess specify http compile` writes `"request": {"unknown": "ignore"}`, and `ESS-HTTP-020` no longer refuses it, still refusing `unknown: ignore` beside a bare `body`. The OpenAPI document writes `{command}.Input` with `additionalProperties: true` for a `json` or `form` route that ignores, its request body saying that a member no field names is ignored and one the path carries must equal the path's value; a binding without `unknown: ignore` keeps its document bytes (beyond10x/ess#752).
- An `ess-http/1` command route may declare `request: {encoding: multipart}`, a `multipart/form-data` request (RFC 7578) with one part per input field, a `Bytes` field a file part, and `parts: {<field>: {filename, media_type, media_types}}` reading a file part's filename and media type into `String` input fields and listing the media types it may carry. `ess specify http compile` writes the encoding and `parts` into `ess-http-ir/1`, fields in name order and `media_types` as written, and a binding without them keeps its compiled bytes; no format version changes. `multipart` on `get` is `ESS-HTTP-020`, a part field without a flat spelling `ESS-HTTP-021`, and the new code `ESS-HTTP-036` refuses `parts` beside another encoding, a key that is not a `Bytes` input field, an entry stating nothing, a source that is not `input.<field>` naming a `String` field the path, a part or another attribute does not carry, and an empty, malformed or repeated `media_types` entry; a refinement that changes them is `ESS-HTTP-012`. In the `ess-http` library `Encoding` has a variant `Multipart`, `Request` a field `parts` of `Part`s and `RequestSpec` a field `parts` of `PartSpec`s, and `is_media_type` is new (beyond10x/ess#754).
- The OpenAPI document publishes a `multipart` route's request body as `multipart/form-data`: an object of one part per input field neither the path nor a part attribute carries, a file part `{type: string, contentMediaType: application/octet-stream}` without `contentEncoding` (an array of them for a `List<Bytes>`) described with the input fields its filename and media type are read into, its `media_types` the part's Encoding Object `contentType`, a `List` part not required since no part is the empty list; the route publishes no `{command}.Input`, and a binding without `multipart` keeps its document bytes (beyond10x/ess#754).
- Both generated servers, `ess generate synthesize --target rust --http` and `--target go --http`, read a `multipart` route's `multipart/form-data` request: a text part as a `form` value, a file part's bytes as the input's `Bytes`, its filename and media type into the input fields `parts` names (`text/plain` where the part states none), a `List` from repeated parts, no part the empty list, and each `Content-Disposition` parameter name matched by its ASCII spelling; a `Content-Type` without a boundary, a body not closed by its final boundary, a file part of a media type outside `media_types`, a non-list part given twice, a part no field names under `refuse`, and a part without the filename a required input reads are `malformed`, naming the part. The Go server answers each such request with the Rust server's bytes. The body is read within the route's request cap, and a binding without `multipart` generates the server source it did (beyond10x/ess#754).
- An `ess-http/1` command route on `post`, `put`, `patch` or `delete` may declare `request.query: [input.<field>, …]`, reading those input fields from the query string beside a `json`, `form` or `multipart` body or a bare `body`, each under its wire name with the flat spelling `encoding: query` reads. `ess specify http compile` writes the list in the order written, and a binding without it keeps its compiled bytes; no format version changes. `ESS-HTTP-020` refuses, at `routes[i].request.query`, a list beside `encoding: query`, on a `get` command or written empty, an entry that is not `input.<field>` naming an input field, one listed twice, and one the path, the bare `body` or a part carries, and `ESS-HTTP-021` a listed field without a flat spelling; a bare `body` needs the path or the query to carry every other field, and a refinement that changes the list is `ESS-HTTP-012`. The OpenAPI document writes each listed field as an `in: query` parameter by the rules of `encoding: query` and leaves it out of the request body and `{command}.Input`. In the `ess-http` library `Request` and `RequestSpec` have a field `query`, and `Request::query_fields` is new; in `ess-gen`, `http::queried` is new (beyond10x/ess#754).
- Both generated servers, `ess generate synthesize --target rust --http` and `--target go --http`, read the fields a route's `request.query` lists from the query string beside the body, each under its wire name as `encoding: query` reads it: a key no listed field names is `malformed` under `unknown: refuse` and ignored under `ignore`, a listed key given twice where its field is not a `List` is `malformed`, and so is a body that names a listed field, whether the query carries it or not. The Go server answers each such request with the Rust server's bytes, and a binding without `request.query` generates the server source it did (beyond10x/ess#754).
- Both generated servers, `ess generate synthesize --target rust --http` and `--target go --http`, read a `json` route with `unknown: ignore`: a member no input field names is dropped at the body's top level, a member the path carries is dropped when it holds the path's value and answered `malformed` naming `body.<wire name>` when it holds another, and a struct inside the body stays closed. A binding without `unknown: ignore` generates the server source it did (beyond10x/ess#752).
- An `ess-cli/1` or `/2` binding binds a required `Boolean` to `{kind: flag, long: <name>}`, a valueless switch that is `false` when absent, and a required `List<T>` to `{kind: option, long: <name>, repeated: true}`, given once per element and `[]` when absent; `ess specify cli` refuses either over an `Optional` or another type, naming the field, and the refusal of a trailing source over another type names the `List<String>` idiom. A binding using neither compiles to the plan bytes it did; generated packages' `src/wire.rs` and `src/runtime.rs` change, so `ess generate cli --check` reports drift until they are regenerated (beyond10x/ess#694).
- An `ess-http/1` binding declares `limits: {request_bytes: N}` at the top and on a route, and `refusals.too_large`: both generated servers read at most that many bytes of the matched route's body and refuse a larger one, the OpenAPI document names the bound under `x-ess-request-max-bytes`, a binding declaring neither keeps every byte it writes, and `ESS-HTTP-034` refuses a limit outside 1 to 16777216 or on a route that reads no body.
- `format: ess-composition/6`: a `conformances` entry may carry `writer: true`, the assertion that the local type only sends the imported one. The pair conforms when the local type can send no value the imported type's reader refuses: a field's `presence` conforms when every absent spelling it writes is one the imported field reads, a required local value is admitted where the imported one is `Optional`, and a newtype, an enum where the imported reference is `String`, a subset of an enum's or a union's variants, a struct or `String`-keyed map where the imported reference is `Map<String, Json>`, an imported `Optional` field left out, an extra field where the imported struct declares `undeclared_fields: ignored`, and a narrower alphabet, a longer prefix or more invariants are admitted. `writer: true` with `reader: true` on one entry is refused when read. `ess-composition/1` to `/5` refuse `writer`, whatever its value, as `unsupported_format` and keep their bytes.
- `ess verify conform synthesize` and `ess verify conform run` take `--jobs <JOBS>` (1 to 256,
  default 1, or `ESS_SYNTH_JOBS` when it is set), which runs the caller readings of a synthesis on
  that many threads: each model a caller reading reuses runs on one thread, and the suite, the
  refusals and the notes are the bytes one job writes. The library offers the same as
  `ess_conformance::synthesize::with_jobs`. A command that synthesizes refuses an `ESS_SYNTH_JOBS`
  that is not a whole number from 1 to 256 with exit 1; `conform run --suite` synthesizes nothing
  and does not read it, and the library falls back to 1. No format version changes
  (`docs/design/parallel-caller-readings.md`).

### Changed

- **Breaking:** the generated Rust and Go servers answer a `form` or `query` key the path carries, on a route with `unknown: ignore`, `malformed` when its value is not the path's, where they ignored it whatever it held; one holding the path's value is still ignored (beyond10x/ess#752).
- **Breaking:** the OpenAPI document writes `{command}.Input` with `additionalProperties: true` for a `form` route with `unknown: ignore`, where it wrote the object closed, and that route's request body says that a parameter no field names is ignored and one the path carries must equal the path's value (beyond10x/ess#752).
- Testing: a test marked `#[ignore = "slow lane: <reason>"]` runs only in `task test-slow`, under the nextest profile `slow`, and `cargo xtask slow-list` names it; the byte-identity and WebAssembly probes that `task test-slow-probes` ran by hand carry the marker, and that task is gone (story:the-test-step-meets-the-test-budget).
- CI: the Start-here walkthrough test runs the `ess` commands of the pages in the test step and runs their `npm` and `go` blocks in the `slow` lane, where `ESS_TUTORIAL_NETWORK=1` is set; no test step sets it (story:the-test-step-meets-the-test-budget).
- CI: `task test-xtask` builds through the host's compile cache and job pool instead of an emptied `RUSTC_WRAPPER` and `CARGO_BUILD_JOBS=2`, compiles in one command and runs the `ess-xtask` tests under nextest, one process per test; no test moved to the slow lane.
- CI: the nine tests of `generated_view_queries` that build generated Rust or Go with `cargo` or `go` run in the `slow` lane; the generation and plan tests of the file stay in the test step.
- In the `ess-composition` library, `WRITER_COMPOSITION_FORMAT`, `TypeConformance::{for_writer, writer}` and `CompositionSpec::with_writer_conformances` are new, `SUPPORTED_COMPOSITION_FORMATS` lists `6`, and `TypeConformance` has a new field `writer`.
- CI: a `slow` job runs `task test-slow` beside the test shards and `Gate` carries it; a pull request skips it only when every changed path is a plan, documentation, UI, infrastructure or `ess-xtask` path, and every other run (`main`, nightly, queue, merge group, release) runs it, so a run that skipped it never stands in for a release; the targeted gate of a patch tag (`Hotfix tests`) runs the slow-lane tests of the crates it tests (story:the-test-step-meets-the-test-budget).
- CI: the seeded and order sweeps of `adversary_u22_pass1` and `adversary_ess0700a_identity_beside_row_set_2` run a reduced set in the test step and the full set in the `slow` lane.
- CI: `synthesis_suite_bytes_table` compares a digest of the sources of synthesis and of every model with a committed stamp in the test step; the byte comparison against the committed tables, with another whole-corpus synthesis test, runs in the slow lane (story:the-test-step-meets-the-test-budget).

### Fixed

- Synthesis witnesses a scenario that needs a related row with chosen field values, a grant whose `name` is `mail` or whose `mode` is `denied` for instance, where the row's creating branch reads several related rows through its input: the setup run is arranged as that branch's own scenario with the chosen values sent, where the scenario was refused (`ESS-SYNTH-003`). The `any:` legs of a refusal over such a row and the scenarios that need it in a later state are witnessed. Suites where the strict search already found the run keep their bytes.
- **Breaking:** the server `ess generate synthesize --target go` refuses a request body holding a member no declaration names at any depth, in a list element, a struct within a struct or beside a union's tag, as the Rust server and the published schema do, answering `400` with the member's path such as `body.tag.label.extra`; it refused one only at the body's first level. A struct declaring `undeclared_fields: ignored` admits one, and the server source of every model with a struct or a union changes.
- The servers `ess generate synthesize --target rust` and `--target go` write `null` for an absent member declared `presence: null_when_absent`, in view rows and every other record, as the published schema requires, where they left it out (beyond10x/ess#799).
- `ess verify conform synthesize` witnesses a `when_subject:` guard comparing a stored list with an input list where the creating command checks that stored list against another of its inputs, such as stored `parties` that must each be a role of the declared `semantics`: the row is created with entries and the creating input chosen to hold them, where the branch was refused `ESS-SYNTH-003` after one row with an empty list. Suites that already witnessed every branch keep their bytes (beyond10x/ess#734).
- `ess verify conform synthesize` keeps each wrong state's `<entity>/state/<S>/refuses/<command>` scenario where the moving branch's `when_subject:` guard compares a stored list with an input list inside a quantifier, such as `forall c in requires: exists g in input.granted: g == c`: the refused send carries a list holding every element the arranged row stores, where the scenario was refused `ESS-SYNTH-003`. Suites whose per-state scenarios were already witnessed keep their bytes (beyond10x/ess#726).
- `ess verify conform synthesize` arranges the related row a setup step reads where a `when_subject:` refusal's row is reached through a branch that also reads a row its input names, such as `already-sealed` reached through `sealed` beside `not-approved: when_related: {via: input.review_id, predicate: approved == false}`: the setup first creates an approved review and sends `Seal` naming it, where the scenario failed on every target. Where no declared command can arrange that row the scenario is refused by name (beyond10x/ess#554).
- `ess verify conform synthesize` writes a declared `unknown_instance:` branch's scenario beside branches selected only by stored fields of the addressed row, such as a `defined(note)` / `not defined(note)` or `flag == true` / `flag == false` pair: the command is sent an identity no row carries with an input its input-decided refusals miss, where the branch was refused `ESS-SYNTH-008`. A suite with such a command gains that scenario and drops the refusal; every other suite keeps its bytes (beyond10x/ess#554).
- `ess verify conform synthesize` witnesses the accepting branch of a command that refuses a missing owner and a missing owned row by `exists: false` and then an owned row of another owner, such as `Bind` beside `other-board: when_related: {via: input.node_id, predicate: board_id != input.board_id}`: the node is arranged under the board the input names, where the branch was refused `ESS-SYNTH-003` (beyond10x/ess#801).
- `ess verify conform synthesize` sends an input's `example:` on a further instance at every leaf that nothing needs told apart: a second row's creation whose guard reads a member, a refusal's input that an accepting branch writes, and an update's own write. Before, the whole input fell back to type placeholders and an implementation that validates the example's content refused the step.
- `ess verify conform synthesize` decides a view filter reading two fields of one referenced row, such as `[incident_id.state == Resolved, incident_id.approved == true]`, on what the row holds: the `<view>/reference/<field>` scenario expects the row shown once both hold, where it expected it hidden because a `Boolean` of the referenced row was compared as text, and failed on every correct target (beyond10x/ess#564).
- `ess verify conform synthesize` witnesses a branch whose guard reads a text input whose type's invariant joins a length rule with a prefix or a suffix, such as `value.count == 2` beside `starts_with: A` and `ends_with: Z`: it sends a value the whole invariant admits, where the branch was refused as `ESS-SYNTH-003` (beyond10x/ess#809).
- `ess verify conform synthesize` witnesses an `exists: false` branch beneath several input refusals over different inputs by searching for an input that refutes all of them at once, where it was refused as `ESS-SYNTH-003` depending on how the inputs were named (beyond10x/ess#804).
- `ess verify conform synthesize` sends a `when_related: {entity, where, exists: true}` refusal again where a sibling input refusal narrowed by `exists: false` over the same entity and `where:` would answer, such as a stored session with an invalid payload expecting `already-initialized`, so a target that checks the payload first fails; the `ESS-COMMAND-004` hint for an input refusal declared below a related-row refusal also names that narrowing (beyond10x/ess#554).
- `ess verify conform synthesize` forces an external refusal marked `before_row: true` once more beside the row a sibling `when_related: {entity, where, exists: true}` refusal arranges, sending that row's input, so a target that looks the row up before it asks the provider fails; the `ESS-COMMAND-004` hint for a branch declared below a plain `external:` refusal also names `before_row: true` (beyond10x/ess#554).
- `ess verify conform synthesize` witnesses an aggregate measure over an expression that declares `skip_absent: true` or `where:`, such as the mean of `ended_at - started_at` over windows some of which are still open: one group holds rows lacking a field the expression reads beside rows holding it, another lacks it in every row and expects the figure absent, and a conditioned measure is arranged beside a row its condition excludes, where the view was refused `ESS-SYNTH-017`. Suites of models without such a measure keep their bytes (beyond10x/ess#561).
- Validation and synthesis of a command with several row-set guards no longer arrange the rows of its earlier selectors again for every combination of row counts they try.
- Synthesis prepares each branch a row-set guard decides once per arrangement context, where it prepared it again for every scenario family and driver that asked.
- A synthesized suite for a command that two actors with attributes are both granted, and that creates its identity, expected the first run's identity in the swapped second run: an event or error payload that copies the identity into a struct member the scenario does not set whole (asserted as `data.id`) held the first run's value while the run sent a fresh one, so the suite failed against a correct implementation. The swapped run now expects the identity it sends in that member, at any depth.

## [0.98.2] — 2026-11-24

### Fixed

- Validation refuses `{subject: …}`, and a `{related: …}` read through a field of the subject, on a `deletes:` outcome naming `deletes:`, with a hint to read the row through an input such as `{related: {via: input.<id>, field: …}}`, where it said the outcome was a `creates:` outcome with no row before it and told the author to read the input (#796).
- `ess generate synthesize --target rust` writes the port of a component that accepts no command and declares no view without a field nothing reads, so the generated workspace builds with warnings denied, where `cargo build` warned that `behaviors` is never read (#793).
- The obligation contract of a command with `when_related:` from `ess/27`, in `PLAN.md`, `plan.json` and the generated obligation comments, states the precedence the interpreted target and the suite follow: input refusals and `before_row: true` externals first, then existence, the held state, missing and present related rows, and the accepting branches, where it put `existing_instance` and `exists: false` before the input refusals (#798).
- `ess verify conform synthesize` tries values an input's type admits where a guard reads the input and the type's invariant refuses the value synthesis started from (a text length or a number range), so the branch is witnessed without an `example:`, where it was refused as `ESS-SYNTH-003` naming a value its own type refuses; the suite of such a model gains scenarios, and one that already passed through an `example:` may send other values beside it (#809).
- `ess verify conform synthesize` arranges the held state of a command's wrong-state scenario on a row whose identity the command's `when:` guard over `caller.<attr>` admits for the caller each step is sent as, and writes no reading whose arranging and refusing callers no one row admits, where it sent a caller that guard refused and the interpreted target failed the scenario (#794).

## [0.98.1] — 2026-11-24

### Fixed

- A section whose live effect is `insert_top` shows one row for a key it already holds, in the terminal renderer, in `ess ui test` and in the generated React app. An event whose key a row of the section already carried inserted a second row above it, so a looping fixture script piled up copies of its rows and two rows shared one row path (a test that advanced 30 s and expected 6 rows saw 9, the keys `[5, 4, 6, 5, 4, 6, 1, 2, 3]`). The held row takes the event's fields and moves to the top, `max_rows` applies after the move, and `insert_or_patch` still patches the held row in place.
- The generated React app repeats a looping fixture script at the time of its last entry, as the terminal and `ess ui test` do. It waited one second longer, and never less than two seconds, so a test that advanced the clock to the last entry's time found a different second cycle in the browser than in the terminal. A script whose last entry is at 0 s plays once in the React app as in the terminal.

## [0.98.0] — 2026-11-23

### Added

- `ess generate synthesize --target rust`, `--target go` and `--target web` carry a finite `Binary64` where they refused the whole workspace with `this target has no qualified finite Binary64 codec`. The positions carried are an entity field, a command's input and response, an event's and an error's field, and a view's field and row, bare, under `Optional` and `List`, in a struct, in a newtype and as a map value. `primitives::Binary64` in the Rust types crate and `primitives.Binary64` in the Go module are checked wrappers that refuse a NaN and an infinity, and both servers read a JSON number rounded once to the nearest binary64 and write the same bytes: `3` as `3.0`, `-0` as `-0.0`, `0.000001` as `1e-6`. A value that is not a number, and a number that rounds to an infinity, are answered `400` naming the path. A guard, a view `filter:` and an `order_by:` over a `Binary64` compare its shortest decimal. The web page gives a `Binary64` field `<input type="number" step="any">`, and `TARGET.md` states that the page holds the value as a JavaScript number. A `Binary64` that is an entity identity, a view parameter, an actor attribute, a binding's delivery context, mapping or selection, or a declared conversion is refused as `missing-representation` with the detail `a Binary64 here is a key, a lookup or a delivery route, which this target does not carry`, and `--target clap` refuses every `Binary64`. A model without a `Binary64` keeps every byte, and no format version changes (`docs/design/code-target-binary64.md`).

### Changed

- CI: a pull request whose every changed path lies under `.engineering/`, none under `.engineering/repro/`, builds no test archive and starts none of the 20 test jobs, and `Gate` passes them skipped for that reason only and says so in its log. A `main` push, the nightly run, a `queue/` head, a merge-group run and the release gate never skip, so a run that skipped never stands in for a release's gate (story:the-test-step-meets-the-test-budget).
- **Breaking.** Validation refuses an `exists: false` branch over one row declared below a `when_related` predicate or row-set refusal over another row, where one request can satisfy both, from `ess/27`: the `exists: false` branch answers first at step 4. Declare it before the refusal, or use `existing_instance:` for an identity that already exists.
- **Breaking.** Validation refuses `<`, `<=`, `>` and `>=` where an operand is an enum, ordered or not, as `type_mismatch` naming the enum, at every format; list the admitted variants with `in: [...]`.
- Every refusal that asks for a newer specification format says where the key goes: its hint
  reads ``write `format: ess/N` on the source that declares the system``, where 79 hints said
  ``declare `format: ess/N` `` and the file the diagnostic points at is often a domain file
  that may not carry `format:`. The 43 such refusals that had no hint now carry one, among
  them `subject-state outcome guards require specification format ess/3`; three current-time
  and calendar-window refusals carry the instruction as their hint instead of at the end of
  their message. A domain file that sets `format:`, `version:` or `domains:` without `system:`
  is told the file that names the system. No format version changes.
- Documentation: it is published only at the project site, and the unified-docs manifest and its two workflows are removed.

### Fixed

- `ess verify conform run --report-out`, `ess verify conform report --report-out` and `ess verify conform mutate --report-out` replace a report file that exists as a regular file in one step: the report goes to a new file beside it and is renamed over it, so a run killed in between leaves the earlier report whole, where the file was truncated first. The replaced file keeps its permissions, and a symbolic link to a regular file replaces that file and stays a link. A destination that is not a regular file, such as `/dev/stdout`, `/dev/null` or a FIFO, is written in place as before, and a directory is refused.
- `ess verify conform synthesize` arranges the setup run of a creating branch that reads two or more related rows as the branch's own scenario is arranged, where the strict search finds no run. A guard over a row beside the creation that reads the input, or a link of the row the creation is filed under compared with the input naming another row, withdrew every scenario that needed the row the branch creates, as `ESS-SYNTH-004` "which no input reaches" or `ESS-SYNTH-003`. On the new fixture the suite grows from 10 to 17 scenarios and the refusals fall from 7 to 3. Every run the strict search finds, and every refusal text, is unchanged. A setup run arranged as its branch's own scenario nests at most 1 level; a branch that would need a deeper arrangement is refused as before.
- Synthesis no longer repeats a witness search for a command equal to one already searched in the same model: with all synthesis changes of 0.98.0 together, the largest reported downstream specification synthesizes in 1,385e9 instructions instead of 1,764e9 on 0.97.4, measured on one thread, and its peak memory rises from 5.8 GB to 6.3 GB.
- `ess verify conform synthesize` witnesses a creating branch guarded on the absence of the row it creates (`when_related: {via: input.<id>, exists: false}` beside `creates:` with `instance: <id>`), where it withdrew that branch's scenario, and every scenario whose arrangement needed two such rows, as `ESS-SYNTH-001` "names one row per value": each row the branch creates for an arrangement carries its own identity. The further run that leaves an Optional reference out sends an identity no row of its scenario holds, also beside a view filtered on the created row's identity, whose expectation accepts the instance names of the distinctions that run retried. Every other suite is byte for byte unchanged.
- Synthesis witnesses a row-set branch that needs rows present where the command creating those rows refuses a missing related row the send names (`when_related: {via: input.x, exists: false}` beside a selector comparing `x == input.x`). From `ess/23` a row's field naming a related row whose identity the scenario sends as a literal is compared with the input as that literal. Where the row-set command addresses the related row as its subject without an `owns` relation, the rows are created naming that subject, not a second row the send does not name. Such branches were refused as `ESS-SYNTH-001`. No format version changes.

Language: 0 general, 0 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.97.4] — 2026-11-22

### Fixed

- `ess verify conform synthesize` and `ess generate synthesize` decide the branch a related row and an input select once per synthesis, where they decided it again for every refusal of the command. Since 0.93.0 the witness search offers more candidates for a list input guard, and the repetition grew with them: a downstream specification of 31 `when_related:` refusals beside list input guards synthesizes in 18.3 s of CPU time instead of 491.9 s on 0.97.3 (88.1e9 instructions instead of 2,536.5e9), faster than on 0.92.0 (71.6 s, 336.5e9).
- The witness walk builds the element of a copied list, and the value of a map's entry, on its input builder and undoes an attempt that fails, where it copied the whole builder for each element at every nesting level: a generic model of a copied nested list went from 3.52e9 to 1.12e9 instructions, and the largest reported downstream specification synthesizes in 415.9 s of CPU time instead of 716.5 s on 0.97.3 (1,250.0e9 instructions instead of 1,782.1e9).
- Synthesized suites, refusals and notes are byte for byte as on 0.97.3. The release build was compared with the released 0.97.3 in 216 runs of 8 commands over `examples/billing`, 21 specifications the reviewers wrote, 3 models of the fixes and two downstream specifications: all are identical in standard output, standard error, exit status and every written file. The downstream specification of 31 refusals writes the same suite, standard output and standard error, and the largest the same suite.

## [0.97.3] — 2026-11-22

### Fixed

- Release: 0.97.2 was tagged but never released: its release gate failed on two tables that did not pin the fixture models the release added. 0.97.3 carries the same content, listed under 0.97.2 below, with its breaking changes: `--component` runs synthesize and report only the operations that component realises, mutation verdicts under `--component` can move from `unwitnessed` to `survived` or `inconclusive`, read-grant scenarios no longer copy the reads of other views, and synthesis and `ess specify validate` repeat less work. The 0.97.2 tag stays, without a release, and `task release-status` names it as such.

## [0.97.2] — 2026-11-22

### Changed

- **Breaking for a run with `--component`**: `ess verify conform synthesize --component <name>`, `ess specify validate --component <name>` and `ess verify conform mutate --emit --component <name>` synthesize and report only the operations that component realises (the commands it accepts or whose domain it owns, the views it owns, the events it publishes, the bindings that invoke its commands) instead of synthesizing the whole system and filtering the result. One component of a generic model of 8 components takes 2.32e8 instructions instead of 7.64e8, and the suite a component's run writes keeps its bytes: 122 component scopes of 97 committed models write the same suites as on 0.97.1. Such a run no longer prints the refusals and notes about another component's operations, nor an `outside:` line for a scenario of another component's operation: a scenario that crosses components is listed only by the run of the component whose operation it is about, so `examples/billing` with `--component invoice-service` reports 0 scenarios outside it where it reported 6, the binding scenarios that `email-service` realises. The refusals and notes of the component's own operations and the facts of the whole model are printed as before, and a kept refusal whose cause belongs to another component is printed as a refusal of its own. A new `scope:` line before the summary says that the run without `--component` is the one that reports other components' refusals, and an `unrealised:` line names the operations no component realises, read off the component map, whose scenarios and refusals no `--component` run reports. Together, the runs of all components no longer cover the whole suite: what they hold and list outside is the whole suite minus the operations no component realises, which the `unrealised:` line names in text output. A command of an unowned domain that two components accept is reported by both runs. A specification that synthesis refuses can report no refusal in any component's run. `ess specify validate --component <name>` reports completeness for that component only. Its JSON and YAML reports have no field for unrealised operations, and their `completeness` section can be absent where it was present. `ess verify conform mutate --emit --component <name>` scores a mutant against the component's own refusals: a mutant whose only gained refusals were about another component's operations moves from `unwitnessed` (`ESS-MUTATE-004`) to `survived` or `inconclusive`, and the exit status moves with it. The exit statuses of `ess verify conform synthesize --component` and `ess specify validate --component` are unchanged. `--suite-format 5` still synthesizes the whole system. Run `ess verify conform synthesize` without `--component` to see the whole system's refusals.
- **Breaking for a committed suite of read-granted views that take parameters**: a read-grant scenario (`<view>/grant/read/…`) no longer copies the reads of other views from the scenario it borrows its arrangement from, and the step that switches the actor before such a read stays: in a generic model of 96 read-granted views the suite drops from 20,264 to 2,024 steps and synthesis from 659 M to 289 M instructions, with the same verdicts and coverage. A read-grant scenario that was withdrawn and refused only because of such a copied read (a struct a target may answer in its short form, a step its suite's format does not admit, a view of another component under `--component`) is now emitted, and its refusal is gone. The ordinary suite keeps its format number; a `--component`, coverage or mutation suite whose only step needing a higher format was such a copied read can drop to a lower one. Re-pin committed suites of models whose read-granted views take parameters: in the largest downstream specification measured for this release, 8 of 797 scenarios, all read-grant scenarios, lose 24 steps in total, each a `query_view` or `expect_view` of a view other than the scenario's own.

### Fixed

- `ess verify conform synthesize` and `ess generate synthesize` search for stored rows and bind them once where they did it per branch, per predicate and per scenario; adopters reported 9 to 37 minutes of synthesis on larger specifications. A build with the fixes of this entry synthesizes one downstream specification in 27.4 s of CPU time instead of 470.7 s on 0.97.1 (107.1e9 instructions instead of 1,822.9e9), a second, small one, which did not finish within 1,800 s on 0.97.1, in 26.9 s, and the largest, which took 2,159 s on 0.97.1 as its adopter measured, in 899.5 s, where the first two fixes took 1,134 s. With the whole release the first two take 24.6 s (102.0e9 instructions) and 24.1 s, and the largest 719.2 s (1,780.8e9 instructions instead of 3,604e9 with the first two fixes).
  - A stored-row search keeps the rows it reached and the branch each input selects, once per synthesis and context: one domain of one entity with 8 commands that move it took 198 to 254 s on 0.97.1 and takes under 10 s, as an adopter reported.
  - A search keeps the branch each command picks on a row and each row's score, so it no longer decides the same guard over the same stored row in every search that advances it: one downstream specification went from 667e9 to 469e9 instructions with the fix above.
  - A stored row is bound to facts once for all the predicates decided over it, where each predicate bound the whole row anew. With the next three fixes, a generic model with 128 additional fields went from 1,261.8e6 to 431.2e6 instructions, generic models of 8, 16 and 24 commands took 17 % fewer, and the downstream specification above went from 469.1e9 to 107.1e9.
  - The inputs an arranging branch sends toward a goal are made once, not at every row the search reaches: a test model makes 49 of the 54 it asks for, where it made all 54.
  - The branch a command picks on a row is found by a hash of the input instead of by comparing inputs.
  - A nested value is projected along one path extended in place instead of a copy per level: 106 path segments instead of 182 at depth 12.
- A model whose actors carry attributes is synthesized once per caller reading, and the two readings in which one caller sends every command are made once per synthesis and keep what their searches found, where every focused run built them anew. On a generic model of 24 commands whose owner is set from the caller, synthesis went from 28.0e9 to 18.5e9 instructions and from 11.3 s to 5.4 s on one thread, 6.0 times the same model without caller attributes where it was 9.1 times; peak memory grew from 149 MB to 228 MB.
- The witness walk no longer builds a candidate input whose varying choice no build reads, such as a member inside an `Optional` the same candidate leaves out or an element of a list it builds empty: one list guard of a generic model builds 20 inputs instead of 37. A downstream specification spent about a fifth of its first synthesis reading in this walk.
- Synthesis makes the rows of creating branches and the runs of value invariants once per model and context.
  - The row a creating branch makes is made once per context instead of once per scenario that acts on it: `examples/billing` makes 15 of the 44 rows it asks for, a generic model 7 of 17.
  - The wrapped view positions of a value type share one run of each branch instead of running it again per position: 5 runs to 1 on a generic model.
- Synthesis arranges related rows, row sets and further rows once where it repeated them.
  - A search for a second row that a related guard accepts runs once where its passes are alike, instead of up to three times: 3 stored-row searches to 1 per such search on a generic model.
  - A row-set branch beside named rows no longer tries its linked arrangement a second time after it failed.
  - A further row of an entity, such as a companion row of a ranked view or a decoy row that steers a guard, is arranged once per model and context instead of once per scenario.
- Synthesis keeps an analysis of the model once per synthesis where it built it again per scenario, per value or per pass.
  - What a command's guards order against instants is analysed once per command, not once per `Timestamp` value sent: a model of 24 instants and 10 commands repeated it 1,473 times, 13.7 % of the run.
  - Each overlap of two input guards is searched once; the check of the finished suite no longer repeats generation's search, which took 9.5 % of the run for 10 exclusive guards (90 searches to 45).
  - One-time response follow-up scenarios share the issuing branch's setup instead of building it once per cell: 128 identical builds became 1 for 8 marked fields.
  - Binding synthesis stops trying further publishers once the only refusal left is one no publisher can change: 6 bindings with 12 publishers ran 6 trigger runs instead of 72.
  - A model is scanned for `Binary64` positions once instead of seven times: a model of 32 commands with no `Binary64` field spent 4.1 % of its instructions (8.9 million) on the repeats.
  - The events a branch must not publish are listed once per emitted-event list instead of once per command: 24 commands emitting one of 160 events spent 4.3 % of the run rebuilding it.
  - Precedence checking no longer rebuilds the sent input of a command without guards (32 rebuilds, 4.1 million instructions, for 32 such commands) and looks a step's command up by name, where 64 commands took 2,080 name comparisons.
  - Fixture setup copies no step where it copied every step of the suite (5,732 of 5,732 on one model), the precondition prelude is copied once per step instead of twice, and format selection scans the suite once instead of twice.
  - Each entity's lifecycle graph is derived once (6 edge derivations instead of 276 on a chain of seven states), and the index from entities to views is built once instead of once per scenario body (1 build instead of 6).
  - A ranked view's sort keys share one driver map (24 keys: 24 checks instead of 299), and the types are traversed for a shorthand once per run instead of once per scenario.
  - A conditioned aggregate measure's `where:` is decided once per row however many measures share it: sixteen sums under one condition over four rows took 64 + 64 decisions and take 4 + 4.
  - A model without aggregate views no longer has its literals collected for them, which cost a model with 240 invariants about 290,000 instructions.
  - A synthesis run with a seed hashes the model once instead of three times.
  - Authoring a scenario file no longer replays it through the interpreter for ties when no outcome of the model holds a `ties: unordered` head: 4 interpreter runs to 0 for a file of 4 acts.
- `ess specify validate` and every command that loads a specification read and check it once where they repeated the work.
  - The loader reads each specification file once instead of three times and the `ess-inputs.yaml` manifest once instead of twice: one downstream specification validates in 994.9e6 instructions instead of 1,377.6e6, `examples/billing` in 19.3e6 instead of 30.6e6.
  - A specification split across many files no longer copies every map-key newtype once per file: validating 512 newtypes in 512 files took 1.85e9 instructions and takes 0.17e9, about what one file takes.
  - The type check no longer slows down with the order type names sort in, and checks each type registry once instead of nine times: a chain of 1,024 newtypes whose base sorts last took 12.4e9 instructions (2.3 s) on 0.97.1, and a chain of 512 examines 1,023 declarations instead of 131,328.
  - Registering a conversion no longer compares it with every earlier one: 256 conversions examine 236 candidates instead of 32,640.
  - Checking peer domains for nesting looks each namespace up by name: 512 domains take 512 lookups instead of 262,144 pair comparisons.
  - Finding the domain that owns a name uses an index: 512 events examine 512 declarations once instead of 131,328.
- The commands around synthesis read, parse and serialize each document once.
  - A coverage suite (`--suite-format 5`) is admitted from the values it was written from instead of being parsed back from its own JSON, which took 16.4 % of the instructions of one downstream specification.
  - Building a coverage suite reads each authored scenario file once; `covers:` comes from the read that compiled it.
  - `ess verify conform synthesize` serializes its suite only when it writes or prints it, and once for a Go or TypeScript package instead of twice.
  - A `--scenarios` path that does not exist is refused before synthesis starts, with the same message and exit status.
  - Selecting many rows from one `--synthesis-seed` file reads that file once instead of once per row (16 rows: 1 open instead of 16).
  - `--check` on generated output reads each file once instead of three times (6 files: 6 reads instead of 18).
- Synthesized suites, refusals and notes are byte for byte as on 0.97.1, apart from the two breaking entries above. The release build was compared with the build before these fixes in 160 runs of 8 commands over `examples/billing`, 15 specifications the reviewers wrote and 3 earlier reproductions: 155 are identical in standard output, standard error, exit status and every written file, and the 5 that differ are all on the specification written to show the read-grant change. An authored file that must be refused with `ESS-AUTHOR-043` is refused by both builds. The suite-bytes table keeps all 476 pinned models and adds 7 rows for new fixtures; the component-suites table keeps the suite of all 117 pinned component scopes, 32 of them with a shorter outside list under the `--component` entry, and adds 7 rows. 28 of 28 suites of models whose actors carry attributes are identical. Of three downstream specifications, two synthesize byte for byte the same suite; the largest changes only under the read-grant entry, in 8 of its 797 scenarios, and its events, provenance, scenario ids and their order are unchanged.

## [0.97.1] — 2026-11-21

### Changed

- Release: the GitHub release body of a release is the committed file `release-notes/<version>.md`, written by hand in the release-preparation commit beside the changelog section. `cargo xtask release notes <version>` validates and prints it instead of rendering the section, `cargo xtask release verify` refuses a release from 0.79.0 on without a valid file, and `cargo xtask release notes --check` validates every file present.

### Fixed

- `ess verify conform synthesize` no longer writes a suite its own interpreted target fails where an
  input guard compares an input with a caller attribute (`writer != caller.principal`) and a
  row-set selector or `forall:` test reads the same input (`writer == input.writer`)
  (beyond10x/ess#805). The run appended with the callers swapped drew that input afresh, as it
  draws every input a selector reads, and kept the fresh value because the guard, read without the
  caller, was undecided before and after; the target answered the caller guard where the suite
  expected another branch. A fresh value now has to decide every input guard as before with the
  step's own caller written in, also on a step that sends a captured instance beside it (the row
  a move command addresses, an input naming a row a `when_related:` guard reads): there every
  guard its literal inputs and the caller decide is held, and a guard reading the captured input
  stays undecided. Where none does, the run sends the input as its own caller's
  attribute, as the first run does, so the scenario keeps its run with the callers swapped or
  reversed. The suite of a model with this shape changes, so committed suites of such models must
  be re-pinned: it sends other values there than before. The same holds for a step that sends a
  captured instance beside an input that an input guard compares with a literal and a selector
  reads: its fresh values are checked against that guard too, so such a model's suite can change
  and can gain scenarios 0.97.0 refused with `ESS-SYNTH-019`. Only where a
  selector reading that input, or any other input the run sends the same value in, pins no other
  stored field to a value drawn afresh, so it would find the rows the first run left, or where one
  of those inputs names a `when_related:` row, does the scenario run once; the note then names that selector or row instead of saying the input's type has too
  few values.

## [0.97.0] — 2026-11-21

### Added

- `ess verify conform run --target process [--target-dir <dir>] [--target-timeout <seconds>] --
  <program> [args…]` runs a suite against a program written in any language, over the new
  protocol `ess-conformance-target/1` (released in 0.97.0). `ess` starts the program without a
  shell, in its own process group and in `--target-dir` (the current directory when absent), asks
  it each question of the conformance target as one JSON object per line on its standard input
  and reads one answer per line from its standard output. The Rust runner judges the answers and
  writes the report a built-in target writes; the report's implementation is the name and version
  the program gave in its handshake. `--target-timeout` is the seconds `ess` waits for each
  answer, 1 to 3600, 30 when absent, plus the time an operation is asked to let pass. A fault (the
  program exits or closes its output, answers after the limit, answers a line that is not valid
  for the operation, answers another request's `id`, writes a number binary64 cannot hold or a
  line over 16 MiB) ends that scenario `error`, kills the program's process group and restarts the
  program for the next scenario, which must name the same implementation. Exit statuses are the
  run's own (0, 1 and 3 from the report and `--strict`), and 2 with no report for no command after
  `--`, a command, `--target-dir` or `--target-timeout` with another target, a `--target-dir` that
  is not a directory, `--known-failing`, a program that cannot be started and a first handshake
  that fails or names a version `ess` does not read. When `ess` receives SIGINT, SIGTERM or SIGHUP
  during the run it kills the program's process group and then ends by that signal, with no
  report, so a shell reports 128 plus the signal number (130, 143, 129) and a Ctrl-C still stops a
  shell loop. `ess verify conform mutate --target process` is refused with exit 2,
  naming the `--emit`, `run`, `--collect` route. The guide page "An implementation in any language"
  holds an adapter in Python that a test runs; the design is
  `docs/design/conformance-target-process.md`.
- `ess verify conform serve --target billing|oracle-fixture` answers `ess-conformance-target/1` for
  a built-in reference on its standard input and output until input ends, as the reference peer
  for an adapter's author: `ess verify conform run --target process -- ess verify conform serve
  --target billing` writes the report `--target billing` writes. Exit 0 at the end of input, exit
  2 at a request it cannot decode, naming the fault's kind and never the line. The library half is
  public as `ess_conformance::process` (`ProcessTarget`, `serve`).

### Fixed

- The text report of `ess verify conform run` writes a C1 control, U+2028, U+2029, a
  bidirectional override or isolate (U+202A to U+202E, U+2066 to U+2069) as `\uXXXX` in a value,
  and applies the same escaping to member names, which it printed as they were: a name or value
  a target under test reported could carry a terminal control sequence. Text without those
  characters keeps its bytes. A process target's own strings are also bounded and escaped where
  `ess` reads them: its implementation `name` and `version` are refused over 256 bytes
  (`identity-too-long`), and every string of a `target_error` is cut at 4096 bytes, each with
  control, line-separator and bidirectional characters written as escapes and a backslash
  doubled, so the text `\u{1b}` and an escaped ESC never print the same.

## [0.96.0] — 2026-11-13

### Fixed

- Two errors of one wire name whose fields differ by an always-written field now bind on one status without `alike:` (`ESS-HTTP-025`, `ess-http/1`): one error always writes a field, by wire name, that the other never writes, and one function decides it for the status check and the `alike` check. A field is always written when its type, through any newtype, is not `Optional` and its outcome is not the unknown-instance answer of its command (the `wrong_state` outcome of a command that moves, updates or deletes an instance its input names and declares no `unknown_instance:` outcome, which answers an unknown instance without its error's fields). With `alike:` such a pair is refused and the message names the field. A pair that differs only in an optional field (also one typed by a newtype over `Optional<…>`), an order or a field's type is still refused in both forms; the refusal states what was checked, that the fields differ and no field one error always writes is one the other never writes, and the forms that validate as written, and makes no claim about what a body can hold. Where both always write one field with values of JSON types that have no value in common (a string against a number), the message names the field and says the binding tells errors apart by which fields are written, not by a field's type. The status refusal says a reader cannot tell the bodies apart only of outcomes whose body form, `encoding` and redirect (both or neither) are the same. `OpenAPI` writes no discriminator for two bodies of one wire name, which one value of `error` names. `ess-http/1` does not move: no key is added and a binding the rule admits is refused by an older `ess`.
- Synthesis sends the overlap of two input-guarded refusals when one guard is a `distinct` predicate over a List input (a blank `site` beside a list whose first and last items share a name, for `missing` declared before `duplicate`), as it does for a `count` comparison, so `conform mutate --class precedence-swap` kills that swap instead of reporting it unwitnessed; a `distinct` overlap no candidate reaches, where synthesis cannot show the overlap empty, is named as a `Note::UnwitnessedOverlap`.
- `ess ui check` resolves the root and the section of every binding path, with or without `--model`, at every field the schema types as an expression (a read's `params`, a navigate's `params`, `binds`, `visible`, `checked`, `when`, a `sets` or `then.set` key, a field's `visible`, a widget's `args`, and every field of a primitive that holds an expression), including in a section, an overlay or a nested node whose `component` or `primitive` comes from a page kind or a `same_as` rather than from the document, and, for `expr_roots`, in the nested nodes of a page kind that extends another: `section.<name>` naming no section of the page and a `section.<name>.<member>` whose member is neither `selection` nor `row` are errors under `section_refs` (a bare `section.<name>` of a real section is not), and `state.<name>`, `params.<name>` and `shell.<name>` naming no state, parameter or shell state in scope where the expression stands are errors under the new `expr_paths`, also in an expression that uses `contains`; a dotted word whose first segment is no root (`bogusroot.x`, `example.com`) stays literal text and draws the new warning `expr_roots`, which names the roots and the quoted form, while a quoted string, a number and a word without a dot draw none. A widget's `args` are read as expressions, so a path under a root is resolved there; a dotted word under no root draws `expr_roots` only where the widget's declaration substitutes that parameter into an expression (directly, or by handing it to another widget that does), and none where it lands in text alone, such as an image's `alt`. A dynamic menu entry's `filter` and a read's `filter` are left to `filter_expr`, `filter_roots` and `filter_paths`, so a path in them is reported once. A widget argument may also name a state the widget's own body declares around every read of the parameter, on the node that reads it or on a node around it (a state declared around one read alone does not resolve at another read of the same parameter); a node's own state is counted for its own `visible` there, as it is for a `visible` written directly, though React does not resolve it in that position (a known gap). And a parameter a widget reads only inside the arguments of a call (`actor.may(args.cmd)`) is a command name there, not an expression position. A document must now declare every state it reads, binds or sets: a renderer drops a write to an undeclared state (React with a console warning) or keeps it in memory only (the terminal), so any `state.<name>` or `shell.<name>` that is read, bound or set and is not declared is an error, and `examples/partner-portal` declares `logo_url` (which an image reads), `invite_token` (which a guard sets) and `settings_search`. `params.<name>` inside an overlay that declares no `params` is not judged, since its opener hands it values. An overlay of a page that declares `params` is held to the page's params and its own (React also spreads the opener's row over them, so `params.<row field>` there draws the error though React resolves it); an overlay of a shell that declares `params` is held to its own (the terminal also passes it the current page's params). `section_refs` and `expr_paths` judge nothing in page kinds, widget declarations or navigation, nor `state.<name>` and `params.<name>` in the frame of a shell; `expr_roots` warns there as everywhere else, including in the nested nodes of a page kind that extends another.

## [0.95.0] — 2026-11-13

### Added

- A page header takes an optional `badge: {text, tone}` (additive in `ess-ui/1`). The generated React header draws the total as a locale-grouped count named `<total> <section title, else rows>`, each `live` channel as a status word (`Live`, `Connecting`, `Reconnecting`, `Stale`, `Closed`) titled with the channel, and the switch as one segmented control that lists the current page and marks it `aria-current="page"`. Navigation links mark the current page, and a page without a header draws its title. The terminal draws the badge after the title, `● <lifecycle>` for live channels, and marks the current switch entry with `▸`. A refused header or badge is reported at its own path.
- Synthesis names the input that breaks an entity invariant when the model declares no outcome for it (beyond10x/ess#738). Where a branch copies an input into an entity (`sets: {value: input.value}`) and no guard keeps the input inside one of the entity's invariants, `ess verify conform synthesize` writes a refusal `ESS-SYNTH-025` per branch (`<Entity>/invariant/after/<Command>/<outcome>`) naming the branch, the invariant, the input that breaks it and the repair (guard the branch on the input, or declare a refusal branch whose `when:` answers it); the `invariant/after` scenario stands beside it, and no scenario expects a refusal the model never declares. A branch whose own `when:` keeps the input inside the invariant, and a model that declares the refusal, get none. The search is bounded (one neighbour per comparison), so a hole it does not reach is not reported. A specification that synthesized with no refusal and has an unguarded branch gains one refusal per such branch, and every repository model and documented example that has one (the predicate reference page's model, `text-length-positions`, `read-api-view-idioms.example`) was changed or re-pinned for it. What an adopter sees on upgrading such a specification: `ess specify validate` and `ess verify conform synthesize` keep their exit status (0), and `synthesize` writes the same ordinary suite bytes and `ess-conformance` version, but it now prints `refused[ESS-SYNTH-025]` lines and "N refusal(s)" where it printed none; `ess specify validate --format json` lists the refusal under `completeness.unscenarioed` (a gate on an absent `completeness` object, or on its count, now fails); a declared-coverage run (`ess verify conform synthesize --suite-format 5`) exits 1, as for any in-scope refusal no authored scenario covers, and writes the coverage suite at `ess-conformance/65` instead of the version its vocabulary selected (for example `/41`). Guard the branch on the input, or declare the refusal branch ahead of it, and the specification returns to 0 refusals, exit 0 and its earlier suite version. A mutation audit that used to report a mutant `inconclusive` reports it `unwitnessed` where the mutant's suite gains this refusal (`examples/gatepass`, `RegisterVisit` guard boundary). A coverage suite whose inventory holds the code is written at suite pair `ess-conformance/64`/`/65`, the coverage side of the pair (row `provenance.suite_version: ess-conformance/64` or `ess-conformance/65` of the formats table in `website/docs/reference/formats.md`, whose text now names the code); the Rust, Go, TypeScript and browser readers refuse the code under a lower major, as for `ESS-SYNTH-023` and `-024`. An ordinary suite keeps its bytes. A `when_subject:` refusal answers an input when every row the entity's invariants admit meets its guard, so a branch whose unanswered inputs such a refusal answers gets no `ESS-SYNTH-025`. The rows tried are the bounded walk's: each stored field the guard reads takes the literals the invariants and the guard compare it with and the values the input sends, one step either side (a `Decimal`, which declares no scale, a tenth of its finest literal's unit; a `String` or enum, those values and one other), and a guard the walk cannot decide reports nothing.
- A record groups its fields under headings, a group or a section may start collapsed, and a layout column or an area may draw its sections in one shared frame (all additive in `ess-ui/1`). A `record` takes `groups: [{name, label?, collapsed?, fields}]`, read-only like the record (a group takes no `save` or `does`; `ess ui check` refuses either at the group's node path). `collapsed: true` on a form group, a record group or a section (a section also needs a `title`) starts it closed under its heading. A layout column, and an area's `place` entry written as a record (`{sections, frame, title?, collapsed?}`), takes `frame: shared` (default `each`): one frame holds the sections, in order, under its optional `title`, and `collapsed: true` starts it closed. `ess ui check` refuses a `frame` other than `each` or `shared`, `title` or `collapsed` beside `frame: each`, `collapsed` without a `title` (on a shared frame or a section) or without a `label` (on a form or record group), and sections of a shared frame that are not consecutive in the page's section order, each at its node path. The generated React project draws a collapsed part as a heading button (`aria-expanded` and `aria-controls`, opened by click or Enter) over a body that stays mounted, so a collapsed form group's fields are still submitted and a collapsed `load: on_visible` section starts its read when opened; a shared frame is one element at the column's or area's path that holds its sections, each marked framed. The terminal draws a record's groups under their labels, a collapsed group, section or frame as its heading line (`▸` closed, `▾` open) opened by `z` (`Z` for the groups, and in a dialog form too), and a shared frame as one bordered block titled by its title at the position of its first section. A document without the new keys generates a byte-identical React project.
- `ess specify validate` refuses an authored `Decimal` literal that binary64 cannot hold exactly, such as `0.1000000000000000000001`, with the new validation code `inexact_decimal_literal`: a number written as a `sets:` or `payload:` value of a command outcome or an `affects:` entry, and a literal in a guard or filter (`when`, `when_subject`, `when_related`, `instances.where`, `affects` `where` and `each.where`, invariants, view filters, measures), in the compact and the mapping form; it was written and displayed as `0.1` before, and a suite synthesized from that value disagreed with the specification as written. A literal inside an `{expr: …}` value and a binding `mapping:` constant are not checked yet. `0.1`, `0.5` and `1e2` validate as before. No format version changes and no persisted byte moves.

### Changed

- The Rust conformance runner compares a `Decimal` in an exact observer (a complete subject, a retained result) by the exact value of the number token a target reports, as Go and TypeScript already did: `0.1` and `0.10000000000000001`, `1` and `1.0000000000000000000000000000000000000001`, `0` and `1e-400`, and two 30-digit integers one apart now replay unequal under Rust, and trailing zeroes never change a value. A Rust target adapter reports a JSON response with the new `ess_primitives::node::Node::from_json_exact` (or `Number::from_json_token` for one token), because `serde`'s `Deserialize` has read a non-integer through binary64 before ESS sees its digits, so a `Node` built that way still compares as the binary64 it was read as. The bound is the one Go and TypeScript share: a JSON-grammar token of at most 512 characters with an exponent within ±512 and a magnitude within binary64; outside it `from_json_token` is `None` and `from_json_exact` an `Err`. An integer within an `i64` is that integer and is written as the integer token; any other exact number is written as the binary64 a run-time number has always been written as, so no byte of an existing suite, report or document moves, and `ess-conformance/58` and `/59` keep their meaning. Grid O `==` `!=`, Decimal column.

### Fixed

- `ess ui test --playwright` now shows a declared command refusal in an unbound build (the plain `httpAdapter` reads the refusal body), matches a list-valued `by_params` on a bound read as the terminal does, and a latency-only view route no longer takes over a replaced view whose path it ends.
- `ess generate types` realizes a struct with a shorthand (`ess/27`) that holds a `Binary64` field on Rust and Go: the compiler-owned Binary64 locations now point into the published `oneOf [value, object]` (`/oneOf/1/properties/<field>` for the object branch, `/oneOf/0` for a `Binary64` shorthand field) instead of a `/properties/...` path that did not resolve, which refused the selection with `model_binary64_layout`. A struct whose shorthand field is itself `Binary64` realizes on Go; the Rust target still refuses it by name (`rust_shorthand_number`), as it refuses every struct written as a number alone. No format changes; types without a shorthand keep their bytes.
- Generated servers answer a command with a retained result (`replays:`) with the `response` its served OpenAPI document requires, for the outcome that creates and for the outcome that replays it. The Rust and Go servers wrote `outcome` and `published` only, so their answer broke the schema they serve, and the generated Rust server for such a command did not compile (a pattern missing the `response` field, and a unit pattern for a struct variant). A command whose event reads a `response` field, without `replays:` and without `returns: true`, still answers without `response`; its Rust outcome encoder now matches the variant with `..`. A command that reads no response keeps its generated bytes.
- A refusal of an input beside held-state branches reads the record back after each held-state send where no view observes the record in its state (a view that projects the identity but not `state`, or is filtered, paged or not `expect`-style), as it did where no view shows the record at all; a target that moved the record on that refusal and published nothing now fails, and where no read-back has a valid send the scenario is withdrawn as `ESS-SYNTH-001` naming the branches tried. A view that publishes `state` keeps its suite bytes. No format changes.
- Synthesis refuses a binding whose invoked command acts on the existing row the trigger's own input names, where the trigger's publishing branch reads that input (a `when_related:` with `exists: false` through it, or an input guard such as `when: account_id != "closed"`), with `ESS-SYNTH-010` naming the branch, instead of arranging the row and sending the trigger down another branch. The interpreted reference run no longer fails every binding scenario of such a model. No format changes; no existing suite-bytes row moves.
- Generated Rust and Go view queries now apply a view parameter that `filter:` compares with a stored field (`title == param.title`) and rank by an `Optional` field or a `Timestamp`, where each stayed an obligation (workbench items 25 and 26). A required scalar parameter is applied as the interpreted target applies it; an optional parameter an equality reads stays owed, named `a comparison with the optional view parameter`, because the interpreted target refuses a read that leaves it out where a generated query would hide rows. An absent value ranks below every present one (`interpret::views::compare`), and a `Timestamp` ranks by the instant it names, so two renderings of one instant in different offsets rank equal and keep the storage port's order. A query that is generated now reads through the storage port's `list`, so a hand-written storage for such a model must implement it; the committed `generated/{rust,go,web}/billing` trees move, where `OutstandingInvoices` (an order over the optional `issued_at`) is generated and no longer an obligation. No format changes.
- A binding refusal scenario (`<binding>/binding/refusal/<outcome>`) for a `when_related:` refusal of a command that also updates the row the trigger acted on now reads that row back: it snapshots the row through an unfiltered read-your-writes view after the trigger and requires it unchanged, and to hold what the arrangement and the trigger left in it (`flag` as arranged, `note` as sent, `grant_id` as moved), after the invocations are counted, so a target whose refused command still writes the row fails. Where no such view shows the row, the steps stay as they were and the synthesis result carries a `Note::PartialObservation` naming the stored fields no view publishes. Re-pins the notes column of the suite-bytes rows of `binding-into-updating-command` and `binding-refusal-policy-swapped-caller`, the models whose suites hold such a scenario without a view of the row.
- Synthesis no longer awaits a send of a system-issued command that claims no branch (workbench item 38). A scenario such as `gap.demo.TakeDefault/outcome/no-default` sent the step before any row carried its identity, the interpreted target answered the await `NotIssued`, and the scenario ended at the runner's deadline (`ESS-CF-AWAIT`, "nothing reached ... after 50 await(s)"); the send is now an `expect_not_issued` of that command, as the step after it, which changes the suite bytes of a model whose suites send such a step. The interpreted target also answers a command whose missing-related-row refusal reads a field of the addressed subject (`parent_id: {subject: parent_id}`) instead of reporting it unsupported.
- A create under a `when_related` row-set uniqueness check, read by a view filtered by identity, with no input examples, now passes on the interpreted target. The synthesized `created` scenario creates a further instance before the subject, and its view read sent the subject's identity as `{kind: observed}`, which the runners resolve to the event's first occurrence (the further instance's), so the view was expected to hold the subject's values and held the further instance's. The read now sends `{kind: instance}` for the instance the scenario captured. No format changes; no suite pinned for a model that already passed moves. Invariant witness reads (an entity invariant after a command, a value invariant at a view) name the subject the same way.
- A `requires: ess X.Y.Z` pin in a manifest below the working directory is no longer silently ignored: `ess specify toolchain which` names the pin it finds below (and refuses two manifests that pin different releases), and a command given the manifest through `--path` refuses, older or newer, naming the manifest, `cd <directory>` and `ESS_TOOLCHAIN=X.Y.Z` instead of warning or pointing at `b10x upgrade`. A minor-line pin and a run under `ESS_TOOLCHAIN` keep their checks.
- Synthesis arranges the rows an input names when a branch copies it into a field carrying a `references` relation, unless anything else reads that field. A creating or updating branch with `sets: {sources: input.sources}`, of a command that no `when_related:` guard, list-of-references guard or row set reads, was sent an identity no step created, so a target that resolves the references it stores refused the accepted scenario. The scenario now creates the referenced rows through the target's creating route first, where a creating branch leaves them (`into:` included), and sends their identities: as many as the witness list held under `cardinality: many` (an empty list stays empty; more than eight is refused by name), the created row under `cardinality: one`. A referenced row whose own creating branch writes a reference from its input is created naming a row arranged before it, down to four rows. Where no route creates the target, `many` is sent the empty list and `one` is refused by name (`<entity>.<relation>`). Only a field nothing else reads is changed, decided by an allow-list: every use of the input anywhere in the resolved command (guards of any form, sets, payload, affects, filters) must be that one copy, and no invariant of the entity, nor any guard, copy or expression of a command acting on it, may read the stored field; anything else, or anything in doubt, is sent the witness value unchanged, as before, and the same holds for a row chained below a command. A suite from a model that writes an input into such a field gains the creating steps ahead of the command (`docs/design/referenced-input-arrangement.md`); no suite format moves. Rows arranged for another command's scenario, commands a related guard arranges, and read reference fields still send the witness input.
- A suite synthesized for `sets: {labels: {append: input.label}}` over a `List<Optional<T>>` now sends the `Optional` element present and asserts it last in the list, beside a run that leaves it out and asserts the `null` that appends. It sent the element absent only, so a target that appended `null` whatever it was sent passed. The scenario of the appending branch (`<command>/outcome/<outcome>`) sends the element as the witness for `T` spells it (a `String` named `label` sends `"label"`), and a second run of the branch on a further row leaves it out; the interpreted target and the generated Rust and Go servers pass both, and a target that drops the element fails the first. An `Optional<List<…>>` the arranging step leaves absent is not asserted yet. A model that appends a required element, or none, keeps its suite bytes (story:a-present-optional-element-is-appended).
- Synthesis creates every related row a child's creator guards under the tenant the scenario sends, so a tenant guard on a parent and on a second related row (a folder) no longer leaves `GetChild/found`, `DeleteChild/deleted` or `CreateChild/created` refused as ESS-SYNTH-001; an `Optional` tenant compared plainly with the input (`tenant != input.tenant`) is created under that tenant instead of being left absent, which the interpreter reports unsupported, on a second related row as on the addressed one. Models without such guards synthesize byte-for-byte as before.
- A row-set command whose accepting branches address different rows (`book-paused` updating a `Book` through `book`, `shelf-paused` updating a `Shelf` through `shelf`) passes its own synthesized suite against the reference interpreter, in either declaration order. The interpreter reads the row of the first declared accepting branch before any branch is selected, and, before a row-set refusal, the row of the branch the request selects (a default included), so a scenario that arranged only its own row was answered `unknown`. A scenario of such a command now also arranges those rows, each resting in a state its branch acts from and named after no instance the scenario already holds (so two fields naming one entity name two rows). A refusal whose row set must be empty is sent a request whose selected branch does not address that entity's rows, and the scenario is refused by name (`ESS-SYNTH-001`, "row set") where none exists, rather than written for the interpreter to fail. `ess verify conform mutate --class precedence-swap` no longer refuses with `ESS-MUTATE-001` on such a model. The ruling is recorded in `docs/design/filtered-related-reads.md`. No suite, source or other format changes; every pinned repository suite keeps its bytes.
- Synthesis witnesses a quantifier over a command-input list with several elements, as it does a stored collection (beyond10x/ess#240, correction 1). `exists t in input.tags: t == "blocked"` was decided by a list of one element, so a target reading only `tags[0]`, only the last element, or `forall` for `exists` passed every scenario; the deciding scenario now sends three or more tags with the deciding one neither first nor last, and the elements beside it are chosen to decide the quantifier the other way (an `exists` that holds has no other element satisfying it, a `forall` that fails has no other element refuting it), built through the element type's invariants. A quantifier nested in the body that one element decides (`exists l in input.lines: exists c in l.codes: …`) is held to the same: the elements beside the deciding one carry a non-empty inner list that decides the inner quantifier the other way, so a target reading the inner quantifier as `forall` for `exists` fails a scenario; a nested `forall` that holds, a nested list whose element type admits one value, and a nested quantifier in a `when_related` predicate are not yet witnessed apart (story:a-nested-collection-quantifier-is-witnessed-apart). A branch whose guard walks a collection and could not be arranged with several entries now says so with a `note:` line naming the scenario and the quantifier: a stored or related collection keyed by a `Boolean` or that no input writes falls back to a one-entry row, and a top-level input list whose element type admits no other value is sent with the deciding element first or last or repeated. Rows of `synthesis-suite-bytes-table.tsv` and `synthesis-component-suites-table.tsv` of models with input-list quantifiers move, each for "input-list quantifiers witnessed with several elements".
- `ess ui test`: a form group with its own `save: on_change` now sends its command on every change in the terminal (the group's `does`, or the form's when it names none), as the generated React form does. `act` on a form (a section's, or an overlay's outside a row) whose own `save` is `on_change` is refused in both renderers (the terminal fails the step, the Playwright spec holds `test.fixme` with the same reason) because the generated form draws no submit; a form whose group alone saves on change keeps its submit. `type` and `choose` at a field of a form group with `collapsed: true` are refused the same way, and a `choose` after a closed group now sets the field it names instead of the one the terminal's cursor reached.
- Synthesis decides a `when:` guard on a command's identity input on the row it sends on the addressed-row and held-state paths, as the subject-addressed paths already did. A complete input-guarded refusal (`pass_id == "frozen"`, `error: Frozen`) or a row-set accepting branch that no row-set refusal answers before was sent a row created as `"pass_id"`, and a branch beside `when_subject_state:` branches (an input guard `pass_id != "main"` beside `closed` and `not-open`, their held-state scenarios and the state refusal) was sent a row created as `"pass_id"` in place of the `"main"` its input was chosen with, so the reference interpreter answered the guard's refusal and a correct implementation failed its own suite. The row is now created under an identity that keeps the branch (`"frozen"`, `"main"`), and the scenario is refused `ESS-SYNTH-003` naming the guard only where a row can be arranged and none such meets it. A row-set accepting branch below a `when_related` row-set refusal, another input refusal sent in each held state, and a state refusal chosen by a stored-row guard are not yet steered. No format changes; no suite pinned in `synthesis-suite-bytes-table.tsv` moves.
- The React renderer stacks a page's `layout.columns` and `layout.areas` into one column below `48rem` (one `@media` rule in the generated `styles.css`, no authored key, no format change): columns stack in their declared order and areas in section declaration order (each area at its earliest declared section), the order the `no_areas: stack` degrade uses, so a two-column page no longer squeezes both columns on a narrow window. A page laid out in `areas` now emits its areas in that order and passes it to `AreasLayout` as an `order` list (an integer-like area name keeps its place), so that page's generated file changes (the grid placement is unchanged); a wide table keeps scrolling inside its column's frame (`ess-ui-react` `narrow_layout`, beyond10x/ess#723).
- `ess-ui/1`: a column or record field whose `visible:` reads `row.` is judged for each row (React and the terminal): a column keeps its header and draws an empty cell where it is false, a card or a record leaves the field out, and a `visible:` that reads no `row.` still hides the whole column; a section whose read has not started (`depends_on` a selection not made yet) draws its `states.empty`, or `Nothing to show yet`, not a loading skeleton; a board row without its `widget_by` field draws `no <field>` and one whose kind no `widgets` entry names draws `No widget for <kind>`, and `ess ui check` warns `board_widget_kinds` at the board for a fixture row of either (beyond10x/ess#723). No key and no format version change; a document whose column `visible:` reads `row.` renders differently, which is the fix.
- Two `when_subject:` refusals of one command whose stored predicates one row satisfies together (`quantity <= 0` before `locked == true`) are witnessed where both hold, on every source format, not only from `ess/27`: synthesis arranges that row, whatever its state, and sends the command in the first declared refusal's own scenario, requiring it and its error, so a target answering the second first fails, and from `ess/23` it snapshots that row before the send and compares it after, as it does the refusal's own row (beyond10x/ess#472). `ess verify conform mutate --class precedence-swap` lists the pair's site, which was `ESS-MUTATE-003` before, and scores it killed; a pair no row can satisfy (`discount == 1` beside `discount == 2`, `quantity < 0` beside `quantity > 10`) is neither sent nor noted and its swap is `equivalent`; a pair some row satisfies that no bounded row reaches is recorded as a `Note::UnwitnessedOverlap` on the first refusal's scenario and its swap is `unwitnessed`, never `survived`. A suite of a model with such a pair gains the overlap send; no format changes.
- The declared themes now render differently in the generated React app (beyond10x/ess#723): `tokens.css` holds one `[data-theme="<name>"]` block per theme other than `theme.default`, with only what it gives differently from `:root`, and the shell sets `data-theme` on the document element from the `chosen_by` state, through that state's own store module, and to `theme.default` before the state has a value or when there is no `chosen_by`; a document without `themes:` generates no `data-theme`. No source or suite format changes.
- **Breaking for a client that sends a list with duplicate keys**: 0.94.0 refused to generate Rust or Go for a workspace in which a struct declares `distinct:` (`rust target cannot emit this workspace`, one line for the first such invariant of each type), a workspace 0.93.0 generated and checked nothing; it generates again, and the generated Rust and Go decoders now check a struct's `distinct: {in, as}` and `distinct: {in, as, by}`. A request whose list holds two elements with the same key is answered `400` with a decode error at the struct's path naming the invariant, in the words the other invariants use. Keys compare as the interpreted target compares them (`website/docs/reference/predicates.md`, "From `ess/22`: distinct list members"), where the published schema's `uniqueItems` compares JSON values and so passes two spellings of one `Decimal` or one instant: numbers exactly, so `1` and `1.0` are one `Decimal` key, a `Timestamp` by the instant it names, text, a `Uuid` and an enum exactly, and an absent `Optional` key is unknown, neither skipped nor one shared null. An entity's or a newtype's `distinct:` invariant still refuses the generated target by name, as does an offset in a struct, and every invariant of a type that a target cannot evaluate is now named, one line each, where only the first of a type was. A struct that declares no `distinct:` keeps its bytes. No format version moves.
- `section.<name>.row`, the first row of a section that reads (absent while the section loads for its params, when it is empty, and for a section without a read), is now a listed binding in the `ess-ui/1` reference and both renderers resolve it for every section with a read: 0.94.0 resolved it in the generated React project for the section the header's title reads only, and never in the terminal, so the same document bound a value in one renderer and nothing in the other. The generated React runtime reports every reading section's first row to its page, clears it when the section holds none, and reports none while the section reads for params it has not answered yet (a read started again with the same params keeps its row, in both renderers); the terminal resolves `row` beside `selection` and gives none to an `on_demand` section that is not loaded; `header.title_from` is unchanged in both. The terminal binds `section.<name>.selection` to the held answer while a collection reads again for the same request, so a section reading by it keeps its record while that read is under way. The overlays of a page and of its shell now see the shown page's sections in the generated React project, as they do in the terminal, so `section.<name>.row` and `section.<name>.selection` resolve in an overlay's params. No key and no format version change (additive within `ess-ui/1`). `ess ui check` admits `row` beside `selection` and refuses, under the new check `section_row`, `section.<name>.row` where the section reads nothing or is a choice, a read whose params read its own section's row, and a cycle of sections that read each other's row, naming the sections; with `--model` it refuses (`row_fields`) a `<field>` the rows of the section's view do not carry, as it does for `title_from.field` (story:a-sections-first-row-is-a-binding-in-the-reference-and-both-renderers-or-in-neither).
- `ess verify conform synthesize` no longer files, for the updating branch beside an `unknown_instance:` creating branch on one identity, a scenario whose last step snapshots an instance no earlier step bound: `ess verify conform run` ended such a scenario as an error (`ESS-CF-SUITE: no earlier step bound the instance`, exit 3) on a valid model once an enum the command's input carries had a further variant. The one-row check now reads the instance from the last call of the command in the scenario's own steps instead of a second run of the branch; where the last call and that run name different rows it reads it from a view without a filter, and a model whose identity views are all filtered keeps the snapshot of the second run's row on the views that run decides admit it, where an earlier step binds that row, and otherwise the scenario is withdrawn with the one-row refusal, as before. Of the committed example models one suite changes: in `crates/specify/ess-compiler/tests/fixtures/create-or-update-stored-fields.yaml` the scenario `demo.desk.SignIn/outcome/reopened` snapshots `seat-3`, the row its last `SignIn` addresses, where it snapshotted `seat`, an earlier row.

## [0.94.0] — 2026-11-11

### Changed

- `ess verify conform mutate`: an `order-flip` on a view key whose tie synthesis cannot arrange (a key after the identity, or behind a key no creating command writes from its input) is now `unwitnessed` (`ESS-MUTATE-004`, exit 3) and lists the baseline's standing refusal under `baseline_refusals`, instead of `survived` (exit 1); a scenario that kills it still wins. No format changes (`ess-mutation-report` and `ess-mutation-manifest` carry the refusal already) (beyond10x/ess#708).
- In fixture mode a confirmed command now changes the fixture rows the way the model says it does:
  a row moved out of a filtered view's state leaves that view, and every section and page that
  reads the entity shows the change, with no reload. `ess generate ui --target react --model
  <spec> --fixtures` carries the model's effects into the fixture project, and `ess ui test
  --model` applies them in the terminal renderer. A command whose effect fixture mode cannot
  apply (no model, more than one success outcome, `creates:`, `affects:`, `instances:`, a move
  from a state the lifecycle does not leave, a view filter it does not evaluate) leaves the rows
  as they were and says `<command> done in fixture mode; its effect was not applied: <reason>`
  where the user acted, and React logs the same line with `console.warn`. A bound build
  (`--model` without `--fixtures`) generates the same files. A row a command changes does not yet
  enter a view that did not list it.

### Fixed

- `ess-ui`: a record field or an export param keyed `action` is author data and is no longer read as an Action, so its refusal names the real node and no false Action refusal hides a later one.
- `ess ui test --playwright` routes the per-test fixture answers instead of marking the test `test.fixme`: a list of view answers is one handler choosing by `by_params`, `fails` is status 500 with its message, a refused command is the refusal body the HTTP data adapter reads as refused (status 422), and a latency per view holds that view's route on the page clock (beyond10x/ess#722). A test using none of these emits the same spec as before.
- The Rust session recorder no longer writes a read that shows the row of a creation whose answer was lost. A creation the target executed and then answered with an error has no operation naming its row, so a correct target was reported as a `FutureRead` violation. The recorder now leaves out of each read one unnamed row per such creation of the view's entity, as the Go and TypeScript explorers do; a row nothing accounts for is still written and still reported.
- `ess generate types --http <binding>`: a command's `.response` root follows the published `{command}.Result`. A command whose route answers every outcome with `response.<field>`, `{member: error}` or `none` publishes no `Result`, so naming its `.response` root is refused as `unknown_root` (naming the command and that its route publishes no `Result`) and `--all-commands` leaves it out. Without `--http` every root keeps its bytes.
- Synthesis witnesses a row-set guard over a field a creating branch fills with a `{related:}` copy of the related row identity: the rows are created naming the related row the send names, and the guard is no longer refused with `ESS-SYNTH-001`.
- Generated Go and Rust decoders check a struct's declared invariants: a request whose struct breaks one is answered 400 with a decode error at the struct's path naming the invariant, in the words a newtype's constraint check uses. A struct that declares none keeps its bytes. The committed example snapshots under `generated/{rust,go,web}` for billing and gatepass move (their structs declare invariants) and are regenerated.
- Synthesis: three specifications `ess specify validate` accepts no longer stop code generation. A command whose `when_related:` error outcomes (`exists: false` or a `predicate`) read the subject in their payload (`parent_id: {subject: parent_id}`), beside an outcome that `moves:` the subject, generated as a panic in both targets (`the plan admits {subject:} only where a row is held`); the refusal now reads the row the stored reference was taken from. An outcome named `self` allocated the invalid Rust variant `Self`; it is now `Self_` and its served wire name stays `self`. Two bounded contexts each declaring a view (or an accepted command) of one last name, served by one component, were refused as `` `things` is allocated 2 times in `port methods:…` ``; the port now serves `gap.one.Things` as `things` and `gap.two.Things` as `things_2` (rule 2 of `codec_names.rs`, the bytes of the qualified names order them) and calls each owed behaviour through its own trait. No source or suite format changes, and every model that generated before keeps its bytes.
- Synthesis witnesses a held-state guard (`when_subject_state:`) where no view publishes the entity's `state`: the row is arranged through its commands, the held state is read through an unfiltered immediate view where one projects it and otherwise named in the scenario's `PartialObservation` note, as the equivalent stored-field predicate already was. Its outcome, error and events are the evidence about the unobserved state. Suites with a `state` view keep their bytes; `occurrence-clock-claims.yaml` and `occurrence-clock-offers.yaml` gain scenarios and notes and lose refusals (beyond10x/ess#732).
- A struct with type `invariants:` published by a `read_your_writes` view no longer makes every scenario that snapshots the complete subject unsynthesizable (beyond10x/ess#730): the complete-subject observation compares it by its declared fields, as it already did a constrained newtype, and its invariants stay the obligation of the value-invariant scenarios. The retained-result profile is unchanged. A type with a `reading:` or a struct declaring `undeclared_fields: ignored` still refuses, and the refusal's help now also names moving the field to a second view that is not `read_your_writes`. No source or suite format changes.

## [0.93.0] — 2026-11-11

### Added

- Format `ess/37`, suite pair `ess-conformance/64` (ordinary) and `/65` (coverage), and delta `ess-diff/24` are open with no construct of their own: a specification declaring `ess/37` reads exactly as at `ess/36`, every reader (Rust, Go, TypeScript) admits the suite pair wherever it admits `/62` and `/63`, `ess verify diff` reads and writes `ess-diff/24` wherever it does `/23`, and nothing writes `/64`, `/65` or `/24` yet. The Go and TypeScript runners now admit suite versions up to `/65`. Counted one-to-one: the spelling `format: ess/37` is admitted and opens no cell of grid R or grid O.
- `ess-ui/1`: a collection column or record field takes `tone` and `tone_by`. `tone_by: <tone map name>` reads the field's own value and `tone` is the tone of a value the map does not name (`neutral` when not written). React draws the value as a badge in that tone when `as: badge` or `as: choice`, and as text in the tone's color otherwise; the terminal draws the tone's emphasis (`neutral` and `success` bold, `info` italic, `warning` underlined, `danger` bold and underlined). A `tone_by` naming no map is `tone_map_refs` at the field, and a map a field names is no longer `tone_map_unused`. A document without the keys loads and renders as before; an older reader refuses the keys as unknown fields.
- `ess-ui/1`: in a widget body, `tone: args.<param>` hands a badge a tone the use chooses, for a param typed `{enum: [neutral, info, success, warning, danger]}`; a param of any other type there is refused at its path.
- `ess-ui/1`: a tone map may be written as bands, `{bands: [{from: 0, tone: success}, {from: 50, tone: warning}, {from: 80, tone: danger}]}`, in `tone_maps` or as a `tone_by.map`. A number takes the tone of the last band whose `from` it reaches; a number below the first band, or a value that is no number, takes the node's `tone`. the loader refuses a `from` that is not a finite number, and a field's `tone_by` that is not a map name; `ess ui check` refuses bands whose `from` do not strictly ascend (`tone_bands`) and does not check a band map named where the values are not numbers.
- `ess infra import kubernetes` reads a cluster whose HTTP edge is the Gateway API. A full scan also reads `gateways.gateway.networking.k8s.io` and `httproutes.gateway.networking.k8s.io` into the observation's optional `gateways` and `httproutes` kinds. A cluster that does not serve them (kubectl's "the server doesn't have a resource type") is not a failed scan: the kind is left out of the bundle, absent and never an empty list, and the scanner prints `not served` beside it and nothing of kubectl's stderr. Any other failure of those requests still refuses the scan. The observation model validates a gateway's `spec.gatewayClassName`, `spec.listeners[]` (`name`, `hostname`, `port`, `protocol`) and `status.addresses[]` (`type`, `value`), and a route's `spec.hostnames`, `spec.parentRefs[]`, `spec.rules[].matches[].path` and `spec.rules[].backendRefs[]`, filling the API's defaults (a parent is a `gateway.networking.k8s.io` `Gateway`, a backend a core `Service`, a path `PathPrefix /`); a backend that names nothing is refused as `INFRA-INGRESS-001`, a missing class, listener port or address value as `INFRA-OBJECT-001`. `infra-observation/3` keeps its version: both kinds are optional, so every earlier bundle reads unchanged, and a namespace topology bundle (`infra-observation/2`) carrying one is refused, because that profile does not collect them.
- The IR resolves a route's references: a `Gateway` parent against the observed gateways and a `Service` backend against the observed services, each in the namespace the reference names or else the route's own. A parent or backend of another kind, such as a `ListenerSet`, is carried with its group and kind and no reference, never guessed. An unobserved gateway or service is an unresolved fact (`gateway`, `service`), and `ess infra infra diagnose` reports it as `INFRA-DIAG-002`, like any other missing reference; no diagnostic code is added. `ess infra infra graph` draws a `gateway` and a `route` node, `attached-to` (route → gateway), `routes-to` (route → service), and a `load_balancer` node for each `Hostname` address in a gateway's status, reached by `exposed-at`; Mermaid draws the three kinds, a hostname outside every namespace. The graph keeps `infra-graph/1`: no reader exists, and a graph of an IR without these kinds keeps its bytes. The adapter report's `supported` list gains `route`. The namespace topology profile does not collect the new kinds.
- The IR records a service account's cloud identity and a load-balancer service's load balancer as typed fields read from named keys, and keeps every other annotation out of the observation and the model. `ServiceAccount.cloud_identity` (`{provider: "aws", role_arn}`) comes from a non-empty `eks.amazonaws.com/role-arn` annotation; `Service.load_balancer` (`{hostnames, scheme}`) from `status.loadBalancer.ingress[].hostname` and the `service.beta.kubernetes.io/aws-load-balancer-scheme` annotation, recorded only for a `type: LoadBalancer` service with a hostname or a scheme, so one still waiting for its address records nothing. `ess infra infra graph` draws a `cloud_role` node keyed by the role's ARN, reached from the account by `assumes`, and a `load_balancer` node for each hostname, reached from the service by `exposed-at`; Mermaid draws a role outside every namespace. The namespace topology profile (`infra-observation/2`) records no annotation and no service status.
- `ess infra import kubernetes` reports the kinds a cluster serves and the scan does not read. A full scan calls `kubectl api-resources --verbs=list -o name` once, after the kinds it reads, and records each served `<plural>.<group>` of a fixed list of watched API groups (network and policy, Gateway API, Istio, the AWS load balancer controller, cert-manager, external secrets, the secrets store CSI driver, autoscaling, KEDA, Karpenter, Argo, Prometheus operator) that it does not read as the observation's optional `unobserved_kinds`, sorted. The key is written only when there is one, so a bundle with none, and every earlier bundle, keeps its bytes and `infra-observation/3`; a reader that does not know the key ignores it. A failed discovery does not refuse the scan: nothing is recorded, the scanner prints `API discovery failed: unobserved kinds not recorded` and nothing of kubectl's output. The import report lists each one under `coverage_gaps` as `served but not read: <kind>`. The namespace topology profile does not run discovery.
- Documentation: the Kubernetes guide gains "What a full scan observes, and what it does not": the kinds a full scan reads (the 17 required or optional kinds and the two Gateway API kinds), that a Secret value is `{"present": true}` and `last-applied-configuration` is removed from Secrets while every other object (ConfigMap values, literal environment values, annotations) is written as the API server returned it, that the IR keeps a ConfigMap value's SHA-256 and length only, which named annotation and status fields the model reads (a service account's IRSA role, a load-balancer service's hostnames and scheme), and what it does not read: StorageClass and PersistentVolume, NetworkPolicy, custom resources, every other annotation, and registries or hostnames as dependencies. The guide also says what `--format dot` draws, and the CLI reference links the section.
- An authored scenario can retire the synthesis refusal it was written for (beyond10x/ess#735). `type: ess-scenario/7` adds `covers:`, a list of exact scenario ids synthesis refused (`example.review.ConfirmDecision/outcome/already-exists`). The refusal stays in the coverage suite, marked `covered_by` the authored scenario in `ess-conformance/65`; `synthesize` exits 0 when every in-scope refusal is covered (its summary ends `, N covered by authored`), and `conform run` reports declared coverage complete only when the covering scenario is selected and every selected scenario passes. An id synthesis did not refuse is `covers.unknown-scenario`; `covers:` below `ess-scenario/7` is refused as an unsupported key. Suites without a `covers:` key keep their bytes.
- A ui test declares how each read and command is answered: `fixtures.views.<view>` takes a list of answers chosen by `by_params`, or `{fails: <message>}`; `fixtures.commands.<command>: {refuses: <code>, payload?}` refuses a command; `latency` takes a map of view to duration; `fixtures.views.<name>` replaces a placeholder read (beyond10x/ess#722).
- The React renderer draws the declared `tokens:`: the generator writes `src/runtime/tokens.css` (one `:root` block of every merged token), `styles.css` reads `var(--ui-*)` for colors, spaces, radii and type, tones and button emphasis read their own properties, and button emphasis moves from `ui-tone-*` to `ui-emphasis-*` in generated markup (beyond10x/ess#723). A document without `tokens:` computes the same values as before.

### Changed

- **Format**: an IR that holds a gateway or route kind, scanned and empty included, a service account's `cloud_identity` or a service's `load_balancer` is written as `infra-ir/4`: `/3` with the optional model maps `gateways` and `http_routes` and the two optional fields. A model without any of them keeps `infra-ir/3` (or `/1`), its bytes and its model digest, so every IR of a cluster without the Gateway API, and every IR already written, is unchanged. Releases before this one refuse `/4` as an unsupported format; this one reads `/1` to `/4`, and refuses a `/3` that holds the maps, a `/4` that does not, a `/4` with a legacy Secret digest, and a map written as `null`.
- Release: a patch tag (`X.Y.Z`, Z > 0) runs a targeted gate instead of the 20 test shards: `Hotfix checks` (`task ci-lint` and `task ci-smoke`) and `Hotfix tests` (the workspace crates changed since the previous tag and their direct dependents, as `.github/scripts/hotfix-scope.sh` selects them), beside the package builds. A change the script cannot map to crates runs the full gate, and so do a minor or major tag and a backfill.
- Release: `publish.yml` publishes a successful release run's artifact as the organization bot, and marks it latest only when it is the highest published version. It needs the `B10X_BOT_APP_ID` and `B10X_BOT_PRIVATE_KEY` secrets and fails, publishing nothing, without them.
- A `graph_editor` section draws its nodes in layers (longest path from the nodes no edge enters, a cycle-closing edge ignored for layering) with an SVG line per edge, labelled by `edges.kind_by`, and lists `node_actions` and `edge_actions` in one menu per node or edge instead of on every node. Actions keep their paths; the edge list stays as the drawing's accessible text, and the Playwright export opens the row's menu before choosing an action (beyond10x/ess#723).
- `ess generate ui --target react`: the runtime's `json.ts` gains `toneFor`, which the badge primitive and the field value share, and `styles.css` gains `ui-field-tone-<tone>` text colors. Every generated project's runtime files change; a document's own pages do not, unless it uses the new keys.
- ui: a declared value format now renders in both renderers or is refused. `unit` on `as: duration` and on a metric `format: duration` takes `ms`, `s`, `m` or `h` (a metric counts seconds by default and shows `h:mm:ss`, no longer `73s`); `as: timestamp` shows date and time and `as: time` the time of day in React and the terminal alike, both in UTC; `as: percent` and a metric `format: percent` take `scale: fraction` (default) or `scale: hundredths`. `as: metric` on a field is no longer a value of `as` (it rendered as text); `ess ui check` refuses it at the field. Additive within `ess-ui/1`.

### Fixed

- `ess specify validate` refuses a command group named like a top-level command or view word of its own component (`DuplicateDeclaration` at `component <name>`, naming the group and the command or view). The generated clap tree used to define that word twice. A new `validate_own_first_level_words` in `ess-domain`, called from the specification beside `validate_shared_binary_words`.
- the `ess/30` enforced-reference proof and synthesis no longer count a create-or-update creator (`unknown_instance:`) as refusing a missing related row first. The `exists: false` branch must answer before the writing branch under the one precedence rule; otherwise the later reading command keeps its `non_exhaustive_branches` refusal naming the writer, and synthesis witnesses its `exists: false` branch instead of calling it unreachable.
- Synthesis: the caller-swapped run renames only the instance and instant names it binds, at the typed positions of the scenario steps. An authored field named `instance` or `instant`, a struct member `kind: observed`, or a singleton-merge value equal to an instance name is no longer rewritten (beyond10x/ess#766).
- `ess-gen`: `http::caller_attributes` (the `x-ess-caller` of an OpenAPI operation) now lists a caller read in an `external:` branch's `when_subject:` predicate and input guard, in an error payload, through a struct attribute's member, and in the input guard beside `when_related:` (via and row-set), through the new `ess_compiler::expression::command_predicate_sites` (beyond10x/ess#740).
- the generated Go and TypeScript explorers now count a required `returns: true` response member answered as `null` as absent, so exploration reports a `response` disagreement naming it, as the suite already refuses that answer as `invalid_input`. A member of the plain `Json` primitive is the exception, since null is one of its own values: it passes when answered as `null` and still fails when left out; a newtype over `Json` keeps the null test. An `Optional` member answered as `null` or left out still passes.
- A default branch on a system-issued step beside a branch guarded by `when_subject:`, `when_related:` or a row-set guard with an input `when:` is awaited stating that input, so a correct target no longer fails its scenario (`ESS-CF-AWAIT`); the guarded branch stays an `ESS-SYNTH-024` refusal.
- A generated React metric over a view that answers an error (501, 404, 500, 403) now draws an alert naming the status instead of `0`, and draws a loading state (`…`, `aria-busy`) before the first answer; a zero is shown only for an answered, empty view.
- `ess infra infra graph --format dot` renders the infrastructure graph as Graphviz DOT instead of exiting 1 with `the infrastructure graph supports mermaid, json, and yaml`, although `--help` listed `dot`. The DOT text draws the node and edge set the Mermaid rendering draws, one `cluster_<namespace>` subgraph per namespace in name order, a cluster-scoped node outside every cluster, each node identified by its kind prefix and IR key (`"wl:shop/deployment/api"`), and each edge labelled with its relation's name (`reads-key-of`, `owned-by`); `dot -Tsvg` reads it.
- `ess infra infra diagnose`: a reference that declares an empty object name, such as an operator-managed StatefulSet's `serviceName: ""`, is reported as `` `serviceName` declares an empty service name; it names no service, so there is nothing to observe `` instead of ``the required service `` was not observed``, which blamed the scan for an empty declaration. The code and severity stay `INFRA-DIAG-002` (`INFRA-DIAG-003` for an optional reference), and a non-empty name the scan did not find keeps the "was not observed" message.
- `ess infra import kubernetes --help` says that `--out` writes the `infra-ir` document as JSON whatever the file extension, and that `--format` selects only the report printed to stdout; it said only "Where to write the compiled `infra-ir` document", and `--out cluster.ir.yaml` wrote JSON under a YAML name. The written bytes are unchanged, and so is `ess import kubernetes`, its flat spelling.
- Synthesis claims an absent payload read through the field's leaf, not as an exact `null` (#765). A top-level `Optional` event field whose source (`{subject: <field>}`, `{related: …}`, `{changed: …}`, an expression, and the rest) the arrangement evaluates to an absent value is now written with no `payload` entry and a leaf that admits no present value, so the field must be absent in whichever spelling its declared `presence` admits. One rule replaces the per-source `{related: …}` and `{changed: …}` helpers. A present value keeps its exact claim. No format moves.
- A presence child beside a comparison on the same `Optional` is witnessed by the input that leaves the field out, and no longer refused with `ESS-SYNTH-022` (#729). Isolation is three-valued: a sibling that reads the path a presence child leaves absent is unknown there and does not block the row. The row goes to the branch the guards select for it. Suites of specifications with this guard shape gain the absent-input step; no format moves.
- A narrowed external branch whose `when_subject` relates an input list or value to a stored one is now witnessed on a row and input the guard holds for, instead of refused `ESS-SYNTH-003` with every scenario behind its state refused `ESS-SYNTH-004`; a command whose only stored-row reader is the narrowed branch is checked against its guard too, and an unsatisfiable guard stays refused (beyond10x/ess#727).
- A wrong-state error branch guarded by a list of held states (`when_subject_state: [A, B]`) is witnessed in the states it lists only; a failed witness is no longer reported against a state the list does not name (beyond10x/ess#732).
- A binding whose triggering command chooses the branch that publishes the event by a `when_related` predicate over the same row the invoked command reads now gets its `flow`, `delivery` and refusal scenarios (#706). Synthesis arranges the row for the invoked command's branch, reads the trigger's guards on it, and sends the trigger down the branch that publishes; a refusal of the invoked command is witnessed through whichever publishing branch the row it refuses sends the trigger down. A trigger predicate that also reads an input, a trigger reading a row of another entity through the copied input, and a trigger that never publishes for a row the refusal refuses stay refused with `ESS-SYNTH-010`; the last one's message now names the trigger's `when_related` predicate and no longer states conditions that hold.
- `ess generate schema validate` and every validator built from `schema_contract::uniqueness::options()` now refuse a non-digit at a digit position of a `date-time` (`202+-10-29T12:00:00Z`, `2026-10-29T1-:00:00Z`); `jsonschema` 0.52.1 took `+`, `-` and `.` for digits. ESS now checks RFC 3339 `date-time` itself.
A command response whose two fields share a wire name is now refused by `ess specify validate` as `duplicate_declaration` / `ESS-COMMAND-006` at `command.<name>.response[<index>]`, so Go and clap synthesis no longer emit a duplicate JSON member. A response may still reuse an input field's wire name.
- An input guard on the plain value of an enum input no longer drops the `exists: false` scenario of the related-row family: synthesis searches for an input every input-guarded refusal misses, and where none does the branch is refused ESS-SYNTH-003 naming the refusal that took the input (beyond10x/ess#731).
- The interpreted target publishes an absent event field in its declared presence: `null` under `null_when_absent`, left out under `omitted_when_absent` or no presence (#765).
- A guard of several `exists` literals is now witnessed across two lists, beside a leaf whose base value refutes it, and under `not`: synthesis fills every such list in one candidate, leaves each literal out in turn, and a target ignoring a negated literal child fails the suite (`ESS-SYNTH-003`/`ESS-SYNTH-022` no longer recorded for these shapes).
- A set guard fed by a subject payload is arranged: a binding whose invoked command picks its branch by a row-set guard over an input the trigger fills from {subject: field} now gets its flow, delivery and on-failure scenarios when the trigger's arrangement created the row storing that field from an input, instead of refusing with ESS-SYNTH-010 (#705).
- Synthesis pins every key of a ranked view's `order_by:`, not only the first (beyond10x/ess#708). For each key after the first it arranges a further row that agrees with the first on every earlier key and differs on that key, through the declared creating outcome, so the `order-flip` of a later key is killed in the audit and in `--emit`/`--collect`. Where no tie can be arranged (an earlier key is the identity or is not written from a creating input, the key is not written from an input, or the view does not show the row), the scenario stands and `ess verify conform synthesize` lists a standing refusal naming the view and the key. Suite bytes of models holding a view with two or more `order_by` keys move; no source or suite format changes.
- Synthesis arranges a row through a creating command whose sibling refusals read an `Optional` input (beyond10x/ess#728). A candidate on which a guard is `Unknown` only because the candidate left that input out is passed over like a refuted one, so a candidate that supplies the input, or decides the guard `false`, creates the row; a command with a stored-field guard no longer loses its scenarios to `ESS-SYNTH-002` for it. Every other `Unknown` still ends the search, and where no candidate serves the refusal is the first such `ESS-SYNTH-002`. Suites that did not refuse keep their bytes.
- An ESS-SYNTH-004 refusal about an entity several commands create names every creator tried, each with its own cause and in the order tried, instead of only the first creator (beyond10x/ess#728). A refusal with one creator, or where every creator fails for the same cause, keeps its text.
- Synthesis witnesses an `existing_instance:` branch beside a `when_related:` guard on the same command: the scenario's first call is now the run the creating branch's own scenario is built from, so a related row that has to rest in a state only other commands reach is arranged, and `ESS-SYNTH-004` no longer refuses it (beyond10x/ess#733). Where no run reaches the creating branch, the refusal names the state the creation creates into (`into:`, else the initial state) and asks for `sets: <field>: input.<field>` only where a creator of the related row leaves a compared field unset from its input.

Language: 0 general, 1 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.92.0] — 2026-11-09

### Added

- `ess-ui/1` React target: `ess generate ui --target react` generates a document holding host slots instead of refusing it. The project exports `src/hosts.ts`, the `HostComponents` registry type with exactly one entry per declared `host` name, each a component receiving `{ adapter, path, page, scope }`: a data adapter narrowed to the slot's declared `reads` and `commands` (`read` of its view, `send` of its commands, and neither where it declares none; any other view or command is refused with status 403 at run time), the slot's node path, the page's route parameters and the scope values in force at the slot's position. `App` requires a registry of that type, and `main.tsx` imports it as `hosts` from the host's own `src/host-components.tsx`, which is never generated; a slot left unregistered, a name no slot declares, and a read or command the slot does not declare each fail `tsc`. A registered slot renders at its position inside the element carrying `data-ui-path` (its path) and `data-ui-host` (its `host`): the page, section or overlay frame where the slot is one, its own element where it is a nested node, a tab's `form` or a field. A document without a slot generates byte for byte as before, apart from the optional `host` prop of the page, section and overlay frames and `host` member of `FieldSpec` in the runtime (story:the-react-project-registers-each-declared-host-slot).
- `ess ui run --tui` and `ess generate ui --target tui`: a document holding a host slot is drawn instead of refused. The terminal cannot draw the host's component, so it draws a placeholder at the slot's path labelled `<host>: <reason>`: a bordered box for a page (below its title and header), a section, an overlay and a node (a section's child, a tab's nested node, a record's item or a form's part), and `│<host>: <reason>│` in place of the value of a field slot (a form field, a record field or a collection cell). The terminal records the region at the slot's path for a page, a section, an overlay, a section's child, a field of a section's or an overlay's own form, and a field slot or a tab's `form` slot of a section's or an overlay's own record, and keys at a form field slot edit nothing, so the form never sends a value the host's input did not set (story:the-terminal-draws-a-host-slot-as-a-labelled-region).
- `ess-ui-test/1`: a `text` or `not_text` check at a host slot's path reads the terminal's label there. A step that acts inside a slot — `act`, `select`, `mark`, `move`, `upload`, `type`, `choose` or `page` at the slot's path (a column slot addressed in a row, `<collection>/rows/<key>/columns/<c>`, included) or a path below it that names no node of the document — is refused by one rule in both renderers, `` `<path>` is host slot `<host>`: the host draws it, so a test cannot act inside it ``: the terminal run fails at that step and the Playwright spec marks the test `test.fixme` with the same reason. A page slot's own header and overlays are the document's and are driven as before. The Playwright spec marks a `text` or `not_text` check at a slot (other than a page) `test.fixme`, because the generated app draws the host's component there and not the terminal's label (story:the-terminal-draws-a-host-slot-as-a-labelled-region).

### Changed

- `ess generate ui --target react` and the terminal renderer no longer refuse a document holding a host slot, which 0.90.0 and 0.91.0 did with "validated by `ess ui check` and not generated yet".

## [0.91.2] — 2026-11-09

### Fixed

- Generated Go conformance runner: a suite holding a complete subject comparison around a system-issued command is admitted. For a `system: true` command's refusal synthesis writes `snapshot_complete_subject`, then `expect_not_issued` (or `await_outcome`), then `query_view` and `expect_complete_subject_unchanged`; the Go admission counted only a sent command between the snapshot and the comparison and refused the whole suite with `complete subject comparison lacks its fresh original pair`, so no scenario ran, while the Rust and interpreted runners passed it. Go now counts an awaited or not-issued step as the one command the comparison brackets, as the Rust admission does, and judges each scenario with the Rust runner's verdict, a row changed behind the refusal included. The TypeScript runner already did (story:the-go-and-typescript-runners-admit-and-judge-an-awaited-optional-suite-like-rust).

## [0.91.1] — 2026-11-09

### Fixed

- Release: 0.91.0 was tagged but never released: its format history lacked the release of `ess/36`, so its packaging refused the tag. 0.91.1 carries the same content, with `ess/36` recorded as introduced in 0.91.1; the 0.91.0 tag stays, without a release, and `task release-status` names it as such.
- CI: the required gate now runs `cargo xtask release verify` with the workspace version whenever that version is not tagged yet, so a release whose packaging would refuse it, such as one shipping a format whose release is not recorded, fails on its pull request rather than after the tag is pushed. The release candidate job of a queue branch fails the same way; before, it read that refusal as "not a dated release" and skipped.

## [0.91.0] — 2026-11-08

### Added

- `ess ui check --model`: a host slot's `reads` and `commands` are held to the specification as a generated node's are, by the same diagnostics: an unknown view is `view_in_model` and an unknown command `command_in_model`, at the slot's `reads` and `commands`; a view or command no `reached_by: network` component serves is refused under the same two ids, in the words the derived binding refuses it in, for a generated node and a host slot alike, so `ess ui check --model` now reports what `ess generate ui` would refuse there; a section slot reading a view no actor can read is `section_readable`; a command the page's `actor` is not granted is `page_actor_grants`; and a read binding a parameter its view does not declare, or leaving a required one unbound, is `read_params`. The binding that `ess generate ui` and `ess ui run` compute with `--model` routes a slot's view and commands as a generated node's, and refuses one the model does not declare, no `reached_by: network` component serves, or an `ess-http/1` binding (`--http`) does not route, naming the slot's path. A slot with neither `reads` nor `commands` is accepted and reaches nothing (story:a-host-slot-reads-and-commands-only-what-it-declares).
- `ess ui check`: rows a host slot reaches are counted as host-covered, never as covered. With `--model` the report counts the model's views and commands three ways: covered, reached by a generated node; host-covered, reached only by a host slot (its `reads` and `commands`, and a field slot's `suggests` and `label_from`); and uncovered. A row both reach is covered, so the covered count is the one the document has with its slots removed. The text report ends its listing with `coverage: <n> covered, <n> host-covered, <n> uncovered of <n> views and commands`, and the `ess-ui-check/1` JSON report carries `coverage: {covered, host_covered, uncovered}`. Every report lists each host slot with its path, `host`, `stands_in_for` and `reason`: a `host <path> <host> stands in for <item>: <reason>` line, and a `hosts` list in JSON. Both keys are optional and left out when empty, so `ess-ui-check/1` stays `/1`: a document without slots checked without a model reports byte for byte as before, and a check with `--model` gains the `coverage` line and key (story:host-covered-rows-are-their-own-count).
- `ess-ui/1`: a collection with `paging: client` takes `pager: {sizes: [...]}` and pages the rows it holds: the React runtime draws the per-page select a server pager draws, starts at the first size and returns to page 1 when a size is chosen, and the terminal pages by the same sizes, `+` choosing the next. A change to the read's params or to what its row filter reads (a search, a filter bar) returns a client-paged collection to page 1, so a filter that shrinks the rows never leaves it on an empty page. `pager.page` is optional in the schema; `ess ui check` still requires it with `paging: server` and refuses `page` and `size` by name with `paging: client`, both as `pager_paging`. `pager_sizes` also refuses a size listed twice, on either pager. Every existing document keeps its meaning (gap B4-7; story:a-client-paged-collection-offers-sizes-and-a-range).
- `ess-ui/1` React target and terminal: every paged collection, client or server, shows the rows on its page as a range of the total, `1-10 of 30`, whenever the page size and the total are known, a server pager's from its page and size params and the server's total; React draws it in an `output.ui-pager-range` beside the page, and the terminal footer reads `page 1/3 · 30 rows · 1-10 of 30 · + 10 per page`. The `ess-ui-test/1` Playwright page step reads the pager's own page `span`, so it also pages a footer that counts its pages or holds a per-page select.
- `ess-ui/1`: `field: .` names the row itself in a collection column or a record field, so a read whose rows are plain strings draws one row per string in React and the terminal, sorts by it and keys each row by it (`…/rows/alpha`); on an object row it reads as an absent value. `ess ui check --model` refuses it by name as `field_in_model` on a view of the model, whose rows are entities, and on a form input; a placeholder read is left to its fixture (gap B4-40; story:a-column-may-show-a-plain-string-row).
- Format `ess/36`: an aggregate measure may compute an expression of its source row, `{avg: {expr: "ended_at - started_at"}}`, `{sum: {expr: "duration_s * level.weight"}}`: the expression reads the row's fields and an attribute of an enum field (`<field>.<attribute>`), and the measure is over its value per row. The result type follows the measure row of grid O, closed whole: `sum` of an Integer, Decimal or Duration is that type, `avg` of any of them `Optional<Decimal>` (a Duration's mean in seconds, six places half-even), `min`/`max` of an Integer, Decimal, String, Timestamp or Duration `Optional` of it; a Duration field takes the same functions. A value that may be absent needs `skip_absent: true`; a read of an undeclared field or attribute, of `now`, or of a path of more than two steps is refused by name. The bare `{sum: field}` keeps its meaning and its IR bytes. The interpreted target and synthesis compute the figure per row with the shared evaluator, varying every field the expression reads, so a target that reads one field of a difference or ignores an attribute fails; an expression measure beside `skip_absent:` or `where:`, a `sum` of Durations and an `avg` of a Duration field no arrangement can tell from a truncating one are refused as `ESS-SYNTH-017`, and generated Rust and Go view queries keep such a view an obligation named by its expression. `ess verify diff` reports a moved expression as `field-aggregate-changed` (`docs/design/generic-language-features.md` § G3, beyond10x/ess#561). Grid O measure rows and grid R measure input.
- Format `ess/36`: an enum may declare `ordered: true`: its declaration order is the order of its values, and `min` and `max` over a field of it read the variant declared last as the greatest, whatever the names spell. `min`/`max` over an enum without it are refused as `type_mismatch`, naming the flag. Below `ess/36` the key, an expression measure and a Duration measure are refused as `unsupported_format_version` naming `ess/36`. `ess verify diff` reports a flipped flag as the enum's `ordered-changed`, in the new `ess-diff/23` (beyond10x/ess#566). Grid O measure `min`/`max`, enum column.

### Changed

- **Breaking for a client that sends a value outside a declared constraint**: the generated Go server's decoder of a newtype enforces what the newtype declares, as the Rust decoder has since 0.62.0: its alphabet, its prefix and its invariants. A value that breaks one is refused with `400` naming the path and the constraint, in the words the Rust decoder uses (`BrokenConstraint() (string, bool)` on the type, which the decoder calls), so a served Go route no longer admits a unit `"m s"`, `"µm"` or `""` outside `alphabet:` and `value.count >= 1`. A constraint the Go emitter cannot check refuses the target by name. A newtype that declares none keeps its exact Go bytes, and the `types/invariant` evaluator is emitted for a newtype invariant as it is for an entity's (beyond10x/ess#579, Go decoder half; story:generated-decoders-enforce-declared-value-constraints, part A).
- **Breaking for a conformance test adapter that reads the await request's compared fields (Rust `AwaitRequest::compared`, Go `AwaitRequest.Compared`, TypeScript `compared`)**: the request for a system-issued command's outcome carries each input value the scenario states, `compared: BTreeMap<String, Node>` in Rust, `Compared map[string]Node` in Go and `compared: {[field]: Node}` in TypeScript, where it carried the field names only (`BTreeSet<String>`, a sorted list; decision-blocker:system-issued-await-carries-compared-values, option A). A test adapter that steers its system's choice issues the command with these values; a target that ignores them is held to them as before, because the runner compares each stated value with the input the answer carries. The interpreted target takes a stated value as the only candidate of its input, so an await stating a value the model leaves open, such as one of two free workers, is now answered with that value instead of unsupported. No suite format moves: `await_outcome` already admitted an optional `input` at suite/52.
- `ess generate ui --target react` and the terminal renderer still refuse a document holding a host slot, naming its path; the refusal now says host slots are validated by `ess ui check` and not generated yet, where 0.90.0 said they would be generated from 0.91.0. Their generation is planned for 0.92.0.

### Fixed

- Conformance synthesis: a creating branch whose input sends a union with a unit variant, run once more per further variant, now captures the row each further run makes and reads it under that capture, so every view check names the identity of the event that created its own row. Before, the further run's view check read `{kind: observed}`, which the runners resolve to the event's first occurrence, so the second variant's row was expected under the first row's identity and the suite failed every target that holds each row under its own (adopter report, repro `union-identity`; story:a-union-variant-scenario-reads-each-row-under-its-own-identity). A further run on a row of its own (an absent reference, a fallback, a union variant) also no longer claims a row value read from the outcome's payload (`{payload: <Event>.<field>}`), which the full invocation's occurrence of the event would answer. A model without a union with a unit variant keeps its suite's bytes, and the runners' reading of `observed` is unchanged.
- Conformance synthesis: an awaited step of a system-issued command states the input a `when:` guard selecting the claimed branch reads, at the value synthesis sent, which the guard admits; before, it stated no input, so a scenario claiming one of two branches that an input guard tells apart (`when: verdict == Passed`, `when: verdict == Refused`) failed a correct target that took the other. The guards read are the claimed branch's own, an `external:` branch's eligibility included, and for a default branch every other branch's `when:`. A branch such a guard selects over an input synthesis sent absent cannot be stated by an await and is refused for its scenario as `ESS-SYNTH-006`, instead of a scenario that fails a correct target. The neutral repro `system-guard` synthesizes seven scenarios and all seven pass on the interpreted target (story:a-system-issued-awaited-step-honours-its-outcomes-input-guard).

### Known

- An `observed` reference written after its event was published twice in one scenario still resolves, in every runner, to the event's first occurrence, neither to the latest nor refused as ambiguous; synthesis still writes one where a ranked view's companion rows are created by the same command as the scenario's own row (it reads the scenario's own row, the first, so such a suite passes a correct target). story:a-union-variant-scenario-reads-each-row-under-its-own-identity stays open for it.
- Conformance synthesis refuses a `sum` of Durations and an `avg` of a Duration field it cannot tell from a truncating one as `ESS-SYNTH-017`; a target computing them wrongly is not caught. A draft story tracks witnessing them.

Language: 2 general, 0 one-to-one, 0 part (general share 100%; cumulative 17%).

## [0.90.0] — 2026-11-07

### Added

- `ess-ui/1`: a node may be a host slot, a declared place the host application draws with its own component and ESS does not draw: `host`, the component name the host registers, a node name unique in the document; `reason`, why the generator cannot draw it, never empty; `stands_in_for`; and optional `reads` and `commands`, the view and the commands the host component uses. A slot stands at a page (its keys beside the page's own; the page then draws no sections and inherits no sections, layout or header from its kind), a section, an overlay, a tab (as the tab's `form` node) or a field (its keys beside the field's own), and its node path is its scope. `ess ui check` refuses a slot without a reason or without `stands_in_for`, two slots of one `host` name, a `host` that is no node name, and `host` beside `component` or `primitive`, as `host_slots`; `ess ui check --hosts <file>`, one registered name per line with `#` starting a comment, refuses a name no slot declares as `hosts_registered`. The schema and the `ess-ui/1` reference carry the shape. `ess generate ui --target react` and the terminal renderer (`--target tui`, `ess ui run`) refuse a document holding a host slot, naming its path, until host slots are generated in 0.91.0. The node is optional, so `ess-ui/1` stays `/1`: a document without a slot loads, checks and renders as before, and an `ess` before 0.90.0 refuses `host` as an unknown key (story:a-ui-document-declares-a-host-slot).
- `ess-ui/1`: a host slot's `stands_in_for` names the generator item it replaces, a composite, a primitive (`text`, `badge`, `icon`, `button`, `link`, `input`, `toggle`, `image`, `divider`) or `none`; any other value is refused by name as `host_slots`. `ess ui check` lists the slots that stand in for `none` as the generator's backlog, each with its path, host and reason: a `backlog` line per slot in the text report and a `backlog` list in the `ess-ui-check/1` JSON report. A document without such a slot reports byte for byte as before (story:a-host-slot-names-the-generator-item-it-stands-in-for).

### Fixed

- Conformance synthesis: a refusal over a list of identities in the input, beside a branch acting on a row the input names, is sent for a row that branch arranges; before, the not-found answer for an identity no row carries came first and decided the refusal's scenario. A branch whose own `when:` guard the empty list refutes is sent the list its witness holds, each element a row created under it, instead of generated identities no row carries. A step creating rows through such a branch gives way to a sibling the empty list reaches instead of being refused `ESS-SYNTH-019`, and where the guarded branch is the only route it is sent a list that satisfies the guard, so the outcomes over the rows it creates are no longer refused `ESS-SYNTH-004`. A vacuous `forall` guard over the list is witnessed the same way, and a swapped-caller run keeps every list guard it sends deciding as before or is left out with its note. No repository model's synthesized bytes moved (beyond10x/ess#761; story:a-list-identity-guard-beside-an-updates-subject-is-witnessed).
- Conformance synthesis: a guard that needs several text literals in one identity list, `all: [exists a: a == x, exists b: b == y]`, is witnessed by one list holding every literal, tried after every other candidate and only for a command with such a guard; before, it was refused `ESS-SYNTH-003`, because a one-element list holds one literal at most. A boundary scenario that moves the list a related guard reads is sent rows created under its elements instead of literals no row carries (beyond10x/ess#761; story:a-guard-over-several-list-literals-is-witnessed).
- `ess-ui/1` React target and terminal: a null entry of an `as: tags` field draws no chip, so `["a", null, "b"]` draws `a` and `b` and a list holding only null draws nothing; before, the React runtime drew a chip reading `null` and the terminal an empty `#`. The tags input neither shows, compares nor writes back a held null: it shows `a, b`, picking a suggestion no longer saves the text `null`, a suggestion named `null` stays offered, and the terminal's edit text has no empty slot (story:a-null-tag-draws-no-chip).

### Known

- Conformance synthesis does not test the negated side of a list guard with a negated child, `all: [exists a: …, not exists b: …]`: no scenario sends a list holding the negated literal, so a target that ignores the negation passes the suite. story:a-list-literal-guard-is-witnessed-beside-other-inputs-and-negation tracks it.

## [0.89.0] — 2026-11-06

### Added

- `ess-ui/1`: a field `as: tags` takes `suggests: {reads, value}`, the values the input offers: one per row of the read, its `value` field (default `name`), or the row itself when it is a plain string. The React runtime draws a button per value the input does not hold yet, which adds it, and keeps typed values whether or not a row holds them, so a tags input suggests existing tags without a create command. `ess ui check` refuses `suggests` on any other field (`suggests_needs_tags`) and, with `--model`, binds the read and a written `value`. A client row `filter` on the read applies to the suggestions, and `ess ui check` checks it as it checks any listing read's filter. The terminal renderer draws the input as before (beyond10x/ess#746).
- `ess-ui/1`: a client row filter may search text, `<a> contains <b>`: it keeps a row whose `<a>`, read as text as `==` reads it, holds every whitespace-separated word of `<b>` in any case, and every row while `<b>` has no words; it binds like `==` and `in`, and `contains` is reserved. A list the server sends whole can now declare the search it narrows in the browser, `filter: row.x contains state.search`, and its filter bar draws the search box again. The checker, the terminal and the React runtime read it alike, and the React runtime reads a toggle's `checked` state in the filter grammar as the terminal does, so a state may use `contains` (beyond10x/ess#745).
- `ess-ui-test/1`: `expect` takes `checked: true | false` at a form field `as: toggle` of a section's or an overlay's own form; the terminal reads the toggle drawn there and the Playwright spec checks the field's checkbox. `checked` anywhere else is refused in both renderers with one reason (beyond10x/ess#744).
- `ess-ui/1`: a page header's help is a node, `pages/<page>/header/help`. The React project draws it with that `data-ui-path` and passes the path in the `help` prop, the terminal records it as a region there, and an `ess-ui-test/1` step may `act` at it to open it and read it with `text` and `not_text` (beyond10x/ess#743).
- `ess-http/1`: a command route may take one input field as its whole request body, bare: `request: {encoding: json, body: input.<field>}`, the field not `Optional` and every other input field carried by the path (beyond10x/ess#748; story:a-command-route-takes-one-input-as-its-bare-request-body). OpenAPI publishes the field's own schema as the request body (a list as `{type: array, items: …}`) and no `Input` object; the generated Rust and Go servers read the body as that field, so a body of another shape is `malformed`; `ess ui` binds the route, and the React and terminal renderers send the field's value alone. `body` beside `form` or `query`, on a `get` command, on a view, naming no input field, an `Optional` one or one the path carries, or beside an input field the path does not carry is `ESS-HTTP-020`. A protocol binding may fix `body` on an open route; the server binding that fills the path in restates it (`ESS-HTTP-012` for adding, dropping or changing it) and is held to the path rule. Compiled IR writes `body` only when declared, so existing bindings compile to the same bytes. `ess_http::Request` is no longer `Copy`.
- `ess-http/1`: two nested route templates of one component and method, one holding the literal at every segment the two differ, are admitted, and the more specific answers, the rule OpenAPI 3.1 states: `/boards/{board_id}/cards/priority` serves `/boards/b-1/cards/priority`, and `/boards/{board_id}/cards/{card_id}` every other card (beyond10x/ess#748; story:a-literal-path-segment-takes-precedence-over-a-variable-one). Crossed templates, each holding a literal where the other holds a variable (`/{tenant}/tasks` beside `/tasks/{id}`), stay `ESS-HTTP-011`, which now names a path both match; the same template twice stays `ESS-HTTP-010`. The generated Rust and Go servers try a method's routes in specificity order, computed segment by segment (`ess_gen::http::dispatch_order`) rather than read off the template text, in which `{` sorts before `~`, and compare a segment with a literal after decoding percent-encoded unreserved characters (RFC 3986 §6.2.2.2), so `%7Earchived` reaches a `~archived` literal; the OpenAPI document keeps its path order and bytes.
- Format `ess/35`: an `affects:` entry over an input list may take a list naming one row more than once, `each: {in: input.<list>, as: <name>, repeated: last_wins}`. Its elements apply in list order, each to the row as the elements before it left it, and no `distinct:` is required: an upsert repeat writes over what an earlier element wrote, so the last element's values stay; a move repeat takes its transition only from a state in its `from`, and is skipped otherwise; a delete repeat is skipped. List order holds inside one entry, so the key is refused as `conflicting_declaration` where another `each:` entry of the outcome writes the same entity. Below `ess/35` the key is refused as `unsupported_format_version`; without it an entry keeps its `distinct:` requirement and its IR bytes. The interpreted target applies the list in order, synthesis sends the held row's element twice and reads back the last values, generated Rust and Go keep the command an obligation naming the key, Entity Runtime lowering refuses it by name, and `ess verify diff` reports declaring it as widening and dropping it as narrowing (beyond10x/ess#748 part 3; story:an-each-write-may-take-repeated-identities-in-list-order).

### Changed

- **Breaking for a root that an older `ess` also generates into or checks**: `ess generate` writes `.ess-output/state.json` as `ess-output-state/4`, and releases before 0.89.0 refuse a `/4` checkpoint as an unsupported output-state version, so once 0.89.0 has generated into a root, every `ess` that generates into it or checks it must be 0.89.0 or later. 0.89.0 still reads `/1` to `/3`. A file generated by an earlier release keeps the `model digest` line or `source_digest` key its stamp no longer carries, so `ess generate --check` reports it as differing until the root is generated again.
- `ess generate`: a generated file carries the digest of its own inputs only. The `model digest` line is gone from every comment stamp (Markdown, HTML, YAML, CSS, JavaScript and synthesized sources), from the Markdown and HTML footers, and `source_digest` from the structured `x-ess-provenance` of the JSON Schema, OpenAPI and AsyncAPI documents; each keeps `generated from`, its `contract digest` and the regeneration command. A change to one entity now rewrites the files whose model slice holds it and leaves every other file byte for byte, where before every file's whole-model digest line moved. The whole-model digest is recorded once per generation instead, as `model` on each projection's owner in `.ess-output/state.json`, which `ess generate` now writes as `ess-output-state/4`; the reader accepts `/1` to `/3` as before. A stamp with the `model digest` line or a `source_digest` key, as earlier releases wrote it, still reads, so a committed file from an earlier release is reported by `--check` as differing from the generated bytes. Records that carry provenance as data (conformance suites, synthesis plans, the documentation IR, `ess generate types`) keep their model digest, and so do a synthesized server's start log and a synthesized web page's provenance panel. The committed projections under `generated/` are regenerated.

### Fixed

- `ess-ui/1` React target: an overlay opened from inside another is drawn on top of it, and the one below stays open with its params and draft; closing the top one returns to it. Before, opening a dialog from a form drawer replaced the drawer and lost its draft (beyond10x/ess#742).
- `ess-ui/1` React target: an export whose `as` is not `json` saves the bytes the view's server answers, through the data adapter's new optional `download`, instead of the read rows as JSON text; an answer in JSON, or an adapter without `download`, exports the rows as before (beyond10x/ess#747).
- `ess ui run --tui`: an inline confirm opened from a graph editor's `node_actions` or `edge_actions` sits under `rows/<key>`, as a collection's row action confirm does and as the React project draws it, so one `ess-ui-test/1` file confirms a node's action in both renderers; a step at such a confirm without its row is refused in both (beyond10x/ess#741).

Language: 0 general, 1 one-to-one, 0 part (general share 0%; cumulative 16%).

## [0.88.0] — 2026-11-06

### Added

- `ess ui test`: a journey step reaches every control a page declares (beyond10x/ess#722 items 1 to 11; story:a-journey-step-reaches-every-control-a-page-declares). New steps: `mark` adds a row to its collection's selection (or takes it out), so a bulk action and its confirm run with `act`; `move: {at, to: up | down}` moves a row of a collection with a `reorder`; `upload: {at, file}` runs an upload action with a file named relative to the test file and sends `{name, content}`; `expect_export: {view, as?, params?}` holds when an export read the view with those params. `open` takes `state`, page state the page keeps in the URL, and a plain `open` starts without it. `act` at a section whose body is a form submits it, and at a `sortable` column sorts as its header does. `choose` sets a form toggle (`true` or `false`), picks in a multiple choice form field, a choice that is a section of its own and a filter bar's time window, and finds an option by its label however long the field's label is. `select` at a row's `expand` shows its detail, which `expect` reads on its own cells. The Playwright spec emits each (an `expect_export` as `test.fixme`).
- `ess ui run --tui`: a form with `save: on_change` sends its command on every change; a multiple choice form field moves between its options with `l` and `h` and adds or takes out one with `space`; a choice that is a section of its own is driven with `j`, `k` and `space`; a filter bar runs its own actions by their keys, and `h`, `l` and `i` stay the view's own keys, never an action's; an upload action asks for a file path and sends the file's name and text, read as the browser reads it (a leading byte order mark dropped, text that is not UTF-8 decoded with replacement characters); an export records the params it reads its view with (`App::exports`) and names them in its notice; a sort of a collection with `sort.mode: server` writes `state.sort` as `{by, dir}`; a row's expanded detail is a region of its own at `…/rows/<key>/expand`.

### Changed

- `ess ui run --tui`: a row moved with `reorder` sends `{id, delta}` with `delta` -1 or 1, as the generated React app does, instead of `{id, direction}`.
- CI: every go-task install (each job of `ci.yml` that runs a task, and the WebAssembly job of `release.yml`) retries the release download up to five times on any error with curl's doubling backoff, and a test shard's `task` steps run only when go-task installed, so an install that still fails stops the job at the install step instead of later as `task: command not found` (story:ci-go-task-install-survives-a-release-download-error).

### Fixed

- `ess-ui/1` React target: a collection draws the controls it declares. A client sort orders numbers by value (5, 10, 1 sorts to 1, 5, 10), and text under a numeric column (`as: number`, `currency`, `percent`, `bytes`, `duration`) as numbers; a column named in `sort.allowed` sorts as a `sortable` one does. A table sits in a frame that scrolls sideways, with a shadow on the side that has more to show, and its row actions take a trailing column headed `Actions` that lies over no declared column; a row's expanded detail spans a row of its own below it. Each `item` node and each toggle row action takes a column of its own, headed by the node's name or the toggle's label, sortable when `sort.allowed` names it. Cards, lists and trees draw the declared sort as a `Sort by` select with a direction button, the select-all of `selection: multiple` above the rows, and each row's actions below (cards) or beside (lists) its fields; a toggle column on a card is drawn in its state. `expand` draws an expand control on each row; `reorder` a drag handle that moves a row one place, or with the arrow keys, sending `{id, delta}` as the move buttons do; `selection: multiple` a select-all, and `bulk_actions` a bulk menu that counts the selection. A selectable-columns state with a `default` list draws only the columns it names (beyond10x/ess#723; story:a-collection-draws-the-controls-it-declares).
- `ess-ui/1` React target: a form sends a toggle nobody touched as its declared default, `false` when none is declared, as the terminal does, instead of leaving it out.
- `ess-ui/1` React target: a filter bar draws its search box when a read on the page is given the record that holds the search state (`params: {filters: state.filters}` for `search: {binds: state.filters.q}`), as it does for a read given the search field itself (story:a-read-given-the-search-state-record-draws-the-search-box).
- `ess verify conform synthesize`: a second, suffixed instance of an entity is created with the input examples the specification gives instead of generated placeholders, and a forced `external:` create of it no longer references an undeclared row. A value a branch decision reads (a create's uniqueness check, another command's row selection, related-row or subject predicate) stays told apart between instances (beyond10x/ess#736; story:a-suffixed-instance-is-created-with-the-inputs-the-specification-gives).
- Docs: the layout-and-validation guide says what the install page says: an exact `requires: ess X.Y.Z` pin makes a newer `ess` run the pinned release from its cache.

## [0.87.0] — 2026-11-05

### Added

- `ess-ui/1`: a field `as: duration` takes an optional `unit: ms | s`, default `ms`, and renders as `h:mm:ss` with the hours unpadded and never folded into days: `73000` with the default unit and `73` with `unit: s` both show `0:01:13`, 26 hours shows `26:00:00`, and part of a second is dropped, not rounded up. The React runtime shows a column or record value in that form and the terminal renderer the same; a form input keeps the number. The loader refuses any other unit, and a `unit` on a field that is not `as: duration`, at the field's path. A metric's `format: duration` is unchanged (story:a-duration-renders-as-hours-minutes-seconds).
- `ess-ui/1`: a choice takes `placeholder:`, the hint shown while nothing is chosen and the text of a dropdown's empty option; a filter bar's `reset` is `true` or `{label}`, the label being the reset button's text; a form group and a field take `help: {text, link}` as the page header does, and a field's help is shown with the input and on its column header. The React runtime and the terminal renderer show all three (beyond10x/ess#723; story:choices-filter-bars-and-forms-render-what-they-declare).
- `ess-ui/1`: a field `as: bytes`, and a metric `format: bytes`, show a byte count in B, KB, MB or GB in 1024 steps, in the React runtime and the terminal renderer. A placeholder read's `fixture:` resolves inside the document's `fixtures.dir`, as view and script files do; a path that already starts with that directory names the same file (beyond10x/ess#723; story:a-value-renders-in-the-form-its-field-declares).

### Changed

- `ess generate openapi`: the document description, the accepting status texts and an outcome's text call an event published to consumers only when the component lists it under `publishes:`, and the description of the `published` property says what the generated servers list: every event the branch emitted, naming those the component does not publish to consumers. A branch whose events are all published keeps its wording; the committed OpenAPI documents are regenerated (story:the-openapi-says-published-only-for-events-the-component-publishes).

### Fixed

- `ess-ui/1` React target: a help link (on the page header, a form group, a field or a column) and a `link` primitive's `href` load only `http`, `https`, `mailto` or relative addresses; any other, such as a `javascript:` address, is shown as text. The page header's help link and the `link` primitive took any address before.
- `ess-ui/1` React target: a value renders in the form its field declares. A `date` field shows an epoch-milliseconds value as a date; `audio` renders a player and `link` an anchor, both loading only `http`, `https`, `mailto` or relative addresses and showing any other as text; a tag holding an object shows its `label`; a `json` input sends parsed JSON and marks invalid JSON instead of writing it to the draft; a `list` input edits a list (beyond10x/ess#723; story:a-value-renders-in-the-form-its-field-declares).
- `ess-ui/1` React target: a dropdown's empty option shows the choice's `placeholder`, else `Select…`, never the state key; a choice is named (its `aria-label`) by the declared `label` of the field or action it picks for, else its placeholder, else its name read as words; the filter bar's time-window select is labelled; `multiple: true` with `style: dropdown` renders a multi-select; a filter bar draws its search box only when a read on the page takes the search's state; a form with `save: on_change` saves each change and shows no submit button; a form's submit button comes first, then its `actions` in their declared order (beyond10x/ess#723; story:choices-filter-bars-and-forms-render-what-they-declare).
- `ess verify conform synthesize`: an `external:` branch declared after an accepting `when:` branch that claims every input (a not-found refusal after `when: move == Open` with one `Move` variant) is refused once, as `ESS-SYNTH-003`, saying the accepting branch declared first answers before the external cause is asked; its help names the repair: declare it above that branch with `before_row: true`, or narrow the accepting guard. It was also refused as `ESS-SYNTH-019`, whose help called it a defect in ess. A second `Move` variant the guard does not claim now synthesizes `not-found` instead of refusing it. The precedence order is unchanged (story:a-not-found-branch-after-a-guarded-move-is-refused-with-its-repair).
- `ess verify conform synthesize`: a value type with invariants that no command, event, error, view, entity, actor, binding or conversion reaches is no longer refused as `ESS-SYNTH-013`; synthesis names it in a note (`note:` in text, `completeness.unanswered` in `ess specify validate --format json`), as it names an unreached `Binary64` position. A type something reaches keeps `ESS-SYNTH-013` (story:a-value-invariant-on-a-type-nothing-reaches-refuses-nothing).
- `ess ui test`: a journey step that acts on a row toggle finds it again in either state. Since 0.86.0 the terminal writes a toggle's action hint with its state mark (`k [x] Enabled`, `k [ ] Enabled`) and the runner compared the whole hint with the plain label, so every such step failed with "the row does not offer <label>"; it now reads a toggle's label behind a `[x] ` or `[ ] ` mark, for rows, sections and overlays alike. An action that is not a toggle still matches its whole label only, so a label that starts with brackets matches as written and a toggle's mark never makes another action match. The rendered hint is unchanged (story:a-journey-clicks-a-row-toggle-in-either-state).
- `ess ui run --tui`: a table column is no longer cut at 28 cells while the table has room. Every column takes the width of its widest cell while the line fits the box; when it does not, the widest columns give up cells, the narrower ones stay whole, none is cut below 28 cells, and a value that still does not fit ends in `…` as before. The generated React project draws a table at its natural column widths and cuts no cell, so it is unchanged (story:a-short-text-column-is-not-truncated-while-the-table-has-room).

## [0.86.0] — 2026-11-03

### Added

- `ess-ui/1` reads take an optional `pager: {page, size, sizes}` beside `paging: server`, naming the read params that carry the page and the page size; `sizes` defaults to `[25, 50, 100]`. `ess ui check` refuses a pager without `paging: server` (`pager_paging`), a pager param that is no param of the read or is not bound to a `state.<path>`, or page and size bound to one state path or one inside the other (`pager_params`), empty or non-positive sizes (`pager_sizes`), and a pager on any read but a collection's `reads` (`pager_outside_collection`). The React collection of a declared pager always shows its footer: Previous, the page (of how many, when the total and size are known), Next disabled on the last page, and with a `size` a labelled per-page select that sets the size and returns to page 1. A read with a `page` param and no `pager` keeps its footer, which now writes the state path that param binds instead of `state.page` (beyond10x/ess#723; story:a-server-paged-collection-has-a-page-size-control).
- `ess-ui/1` value labels: `labels:` on a field and on a `badge` primitive gives the text shown for a value, as a map written out or as the name of an entry of the new document-level `label_maps`, which the loader resolves as it resolves `tone_by.tones`. Booleans are keyed `"true"` and `"false"`; a value the map does not name shows its raw value, and a badge keeps the raw value in its class and its tone. A choice column with fixed `options` shows each option's label. The React runtime and the terminal renderer show the labels; `ess ui check` reports a name that resolves to no map (`label_map_refs`, error) and a map nothing names (`label_map_unused`, warning) (beyond10x/ess#723; story:a-value-shows-its-declared-label-beside-its-tone).

### Changed

- CI: the feature-off archive job frees runner disk before it builds, as the workspace archive job and the test shards already do, and every one of these jobs prints `df -h /` before and after freeing. After each archive build and each shard's workspace and feature-off tests, a step that runs even when the job fails prints `df -h /` and the size of `target/` and the temp directories (story:ci-test-shards-leave-evidence-when-the-runner-runs-out-of-disk).

### Fixed

- `ess-ui/1`: a row toggle that runs a command shows the row's state instead of always rendering off. An action takes an optional `checked:` expression (valid only with `as: toggle`, else `checked_needs_toggle`); without it, a `does:` toggle shows the `<expr>` of its one `bind` entry written `not <expr>` (every path in `<expr>` from row, params, state, shell or args), and a `sets:` toggle keeps the key it sets. A `does:` toggle with neither warns `toggle_state_unknown` and renders off; no row field named like the action is read. One function, `ess_ui::toggle_state`, resolves the expression for the React project and the terminal, which reads it in the filter grammar and marks a toggle in its action hint `[x]` or `[ ]`; a `checked:` outside that grammar warns `checked_unreadable`, since the terminal cannot evaluate it. The React runtime reads a negative number such as `-1` in a display expression. A column `as: toggle` renders a disabled checkbox labelled by its column in React, not the text `true` or `false` (beyond10x/ess#723; story:a-toggle-shows-the-row-state-it-flips).
- A refused `ess-ui` document is reported at the refused node's own path: an earlier list entry whose name or `field` is a key the schema holds an action under (a form field `{field: action}`) was read as an action and reported first, as `unknown field 'field'`, and a refused key in a section's `states` is reported at that state (`…/states/empty`); an entry of a map the author names (a tone map, label map or theme, or a state type's field) is no longer read by its name as a section's `states` or an action. An export's `params` may now be a map `{<param>: <expr>}` beside the single expression (`same_as(<section>)`); on one of a collection's `bulk_actions` a param may read `selection.<field>`, which the React runtime evaluates in the action's scope, and anywhere else (`bulk: true` included) check `export_selection` refuses it; a `params` of neither shape is refused naming both. An empty state may carry a `title`, shown as a heading above its message in React and as a line before it in the terminal; an empty `title` is no title in either (beyond10x/ess#723; story:a-refused-node-is-reported-at-its-own-path).

## [0.85.0] — 2026-11-03

### Added

- Format `ess/34`: a compensating refusal (`compensates: true` beside `external:`) may delete its addressed row with `deletes:` and `instance:`; the interpreted target removes the row and answers the error, and its scenario requires the error, no event and the row absent from every immediate view. Below `ess/34` the delete keeps its `refusal_mutated_state`, now naming `ess/34`; from `ess/34` the `missing_declaration` of a compensation declaring no change names `deletes:` in its message and hint. From `ess/34` a named `when:` or `when_related:` refusal of a command addressing an existing row snapshots that row completely and requires it unchanged; below it suites keep their bytes. At every format, a further witness of a deleting branch (a conjunct of a compound guard's complement) requires the deleted row absent instead of present (beyond10x/ess#581, #585, #587; story:every-witness-reads-back-its-outcome-effect).
- `ess verify conform mutate` lists each site a selected class excluded or left without a live mutant, with its reason, under `unmutated_sites` in the report (`ess-mutation-report/8`) and the manifest (`ess-mutation-manifest/7`), and as `unmutated <id> (<reason>): …` lines beside the stillborn mutants. The summary line gives `; S of N site(s) scored`. `transition-to` takes the first other state the model admits, or lists the transition as `no_admissible_state`. `sets-retarget` retargets a creating or `Optional` write that has no sibling input of its type to a literal, or lists it as `unobserved_field` where nothing in the model reads the field, so no target could tell the literal apart. Where the selected classes find only unmutated sites, the `ESS-MUTATE-003` refusal prints each one. `--fail-on-unmutated` makes such a site, or a stillborn mutant, block exit 0. The default exit status is unchanged, and a report or manifest that lists no such site keeps its format and bytes (story:the-mutation-audit-reports-the-sites-it-could-not-mutate).
- `ess verify conform mutate` audits actor grants with two new classes, `grant-drop` (one command removed from one actor's `may:`) and `grant-add` (one served command added to an actor that lacks it). Where either is selected, which the default selection does, the baseline and every mutant's suite keep their `<command>/grant/denied` scenarios, a `grant-drop` mutant's refusal is sent as the actor that lost the grant, and a `grant-add` mutant's suite sends the command as the actor that gained it, also where an actor carrying attributes holds it. A grant of the system actor (`system_actor`) or of a command nothing serves (`command_not_served`), and a `grant-add` no scenario can be sent for (`attributed_holder`), is listed as an unmutated site. A grant mutant takes `ess-mutation-manifest/7` and `ess-mutation-report/8`. A selection without a grant class keeps its baseline, its bytes and its ids (story:the-mutation-audit-covers-actor-grants).

### Changed

- The precedence section of `docs/design/cross-record-and-stored-field-guards.md` states how an input refusal and an `unknown_instance:` or `exists: false` branch are ordered in each format: the input refusal answers first from `ess/27`, `ess/29` refuses either declared above it naming both and the order, and below `ess/29` either order validates. No behaviour changes. Validation and the interpreter already agreed, and so did both explorers on the `unknown_instance:` pair; they leave a `when_related:` command out. Tests now pin it (story:unknown-instance-and-input-guard-agree-on-order).
- The scenario of a non-refusing `unknown_instance:` branch reads every immediate view of the addressed entity afterwards and requires no row with the identity it sent, so a no-op that stores a row fails; where no such view exists a note names the scenario and the entity. ESS-COMMAND-005 for an `instance:` without an effect now names `deletes` among the effects, and its hint names `deletes:` and `unknown_instance: true, refuses: false` (story:a-delete-may-have-a-no-op-branch-that-emits-nothing).
- CI: the test archives are built with their symbol tables stripped, about a quarter smaller, and each archive download attempt may take 40 minutes instead of 30, so a shard on a slow runner gets its archive.

### Fixed

- The generated explorer (Go and TypeScript) no longer expects an arranged `external:` branch where a branch the stored row selects (its held state, or a predicate over its fields) holds. The interpreter answers the held state first, as the precedence order does, so a target in that order failed exploration naming the external branch (story:explorer-and-interpreter-agree-on-external-cause-for-stored-record).
- The generated explorer (Go and TypeScript) fails a target whose answer to a `returns: true` outcome leaves out a required member of the command's `response`, naming the outcome and the member. It compared outcome, error and events only. Values are not compared, because the model determines none (story:go-explorer-compares-direct-response-members).
- A package whose suite is scoped to one component (`ess generate synthesize --component`) explores only the commands that component accepts or whose domain it owns, and the views of the domains it owns. It explored every command of the whole model, so a target implementing that component failed on the other components' commands unless `AllowExcluded` was set (story:component-explorer-walks-only-its-component).
- Go synthesis copies a required event field into an Optional command input as a pointer to its value, so the generated module builds; it assigned the value into the `*T` field and `go build` refused it. An Optional value into a required binding input or payload field stays refused by validation as `type_mismatch` unless a binding condition or an outcome guard proves it present (story:go-synthesis-refuses-an-optional-into-required-assignment).
- Go synthesis of a served component named `server` or `wire`, or of two served components with one Go stem, writes the component's surface file under a repaired name (`server/servercomponent.go`); it panicked on `two artifacts claimed server/server.go`. Two artifacts claiming one path are now a `path-collision` target failure naming the path and both artifacts, never a panic (story:go-synthesis-repairs-a-served-component-named-server).
- `--target clap` generates one crate for components that declare the same `cli.binary`, whose tree defines every group and command of every such component, as `main.rs` already dispatched them; the tree held the first component's only. `ess specify validate` refuses, as `duplicate_declaration`, a group, command or view that two components sharing a binary both declare, naming both. A model with one component per binary keeps its bytes (story:components-sharing-a-cli-binary-generate-one-tree-with-every-group).
- A view row field an outcome sets from an `Optional<T>` input through the declared `Optional<T> -> T` conversion is asserted at the value sent, so a target that stores another input there fails; a conversion synthesis cannot compute leaves the field out and is named in a note (story:view-asserts-field-set-from-optional-input).
- A guard's boundary row for a `deletes:` branch is sent for a row of its own, arranged fresh, as for a `moves:` branch; it was sent for the row the scenario's own act had already deleted, so the interpreted target failed it (story:a-boundary-row-of-a-deleting-branch-is-sent-for-a-row-that-exists).
- `ess verify conform mutate`'s `error-swap` mutates a refusal that says where its error's fields come from (a `payload:` entry keyed by the error): the entry is re-keyed to the error swapped in where the two have the same fields and dropped otherwise, and the first error that compiles there is taken. Such a refusal had only a stillborn mutant (`ESS-COMMAND-001`, or `ESS-COMMAND-004` on an `unknown_instance` refusal); one where no error compiles is listed as `no_compatible_error_alternative` (story:error-swap-mutates-refusals-that-carry-a-payload).
- `ess verify conform mutate --target interpreted` runs its synthesized scenarios on the scenario clock `run --target interpreted` uses, so on a model with a `now` guard the baseline executes every scenario `run` passes (it was refused as "nothing scored" or left them unsupported) and a guard mutant on that guard is scored by the scenario that pins it. A target that keeps its own clock declines the new defaulted `ConformanceTarget::take_command_clock` and runs as before; a model with no `now` guard keeps its report and manifest bytes (story:mutate-interpreted-synthesized-scenarios-run-on-the-scenario-clock).

Language: 0 general, 1 one-to-one, 0 part (general share 0%; cumulative 16%).

## [0.84.0] — 2026-11-03

### Added

- `ess generate ui --target react|tui` and `ess ui run --tui` take `--http <binding>` (and `--refines <binding>`) with `--model`: the generated route table carries the method and path the `ess-http/1` binding declares for each view and command, and the field or parameter each path variable carries, so a generated UI calls the routes the server `ess generate synthesize --http` writes for the same binding serves. A view or command the document names that the binding does not route, or a command it reads as `form` or `query`, is refused naming it and the binding's file. Without `--http`, and with a binding that restates the derived routes, the generated bytes are unchanged (beyond10x/ess#713, story:a-generated-ui-calls-the-routes-its-http-binding-serves).
- The React runtime of a project generated with `--http` refuses a path variable whose value is `.` or `..`, as it refuses an empty one, so a request never resolves to another route (story:a-generated-ui-calls-the-routes-its-http-binding-serves).
- A command the `--http` binding serves on `get` is sent by both runtimes without a body; one whose path does not carry every input field is refused by `ess generate ui` and `ess ui run`, naming the command, the fields and the binding (story:a-generated-ui-calls-the-routes-its-http-binding-serves).
- A path variable whose command input field is renamed on the wire is filled from the field's wire name or its model name, whichever a `bind` sends; the route table carries the model name as `path_aliases` (story:a-generated-ui-calls-the-routes-its-http-binding-serves).

### Changed

- An authored act whose `outcome:` names a branch that declares no error also requires that no error came back (`expect_no_error` after its `expect_outcome`), so a target that answers the success branch under its own name with an error fails the step; it matched the outcome name alone and passed. A refusing branch is unchanged. `expect_no_error` needs `ess-conformance/11`, which every suite the CLI writes already states (a synthesized or authored suite `ess-conformance/34` or above, a coverage suite `ess-conformance/35` or above), so no suite format moves; a library caller assembling an authored suite by hand from `SuiteProvenance::of` (`ess-conformance/4`) calls `select_fresh_format_for`, admits it and runs it with `Runner::run_admitted`, as the CLI does (`Runner::run` refuses a suite at `ess-conformance/5` or above). The committed billing suite's two authored scenarios move their bytes (story:authored-success-step-asserts-no-error).
- The generated Rust codecs, which the Rust server reads a request with, refuse at decode, before anything is stored, a `Timestamp` that is not an RFC 3339 `date-time` (at the top level, in an `Optional`, a `List`, a struct field and a map key) and a member a closed JSON object does not declare (a command's input, a struct without `undeclared_fields: ignored`, a union branch); the server answers `400`, or the binding's `refusals.malformed`, naming the member's path, where it stored the value or dropped the member (beyond10x/ess#707). It is the default and not an opt-in, because the OpenAPI document the server serves already refuses these bodies; a struct declaring `undeclared_fields: ignored` and a `Json` value stay open. The same decoders read the log: a generated Rust server's `decode_system_event` now refuses an envelope an older server wrote with a free-text `Timestamp` or with an extra member in a closed struct. The generated Go server reads a `Timestamp` as the Rust one does, at every position a view parameter included, so the two servers still answer one request alike.
- The generated Go server answers a JSON command body holding a top-level member no input field names with `400`, or the binding's `refusals.malformed`, before the port is called, as the Rust server does: on a bound `json` route, whose `unknown` is `refuse`, the only value a JSON request admits, and on a route derived without a binding, whose default request is `unknown: refuse` too. It ran the command. Go checks the body's top level only; a member inside a nested object is not refused.
- Known limit (not a fix): an `Optional` command member sent as `null` is still taken as absent by the generated Rust server while its served OpenAPI refuses the body; tracked as a backlog story.

### Fixed

- Synthesis writes `<command>/grant/denied` for a command acting on an existing row beside a view of its entity ranked by `order_by` (beyond10x/ess#712). The `ranked` view check sends a second creating command after the command's own send, and the grant template read only a scenario's last send, so the refusal was withheld with a note that no scenario sent the command into an accepting branch. Where no scenario ends in the command's accepting send, the template is now the command's own last accepting send, with every later send dropped. Every suite that already had its `grant/denied` scenarios keeps its bytes.
- `<view>/grant/read/denied` reads the view as every actor of the view's own domain its grant does not name, in name order, and then as no actor. It used to read it as the lowest-named ungranted actor of any domain, so a target admitting an ungranted actor of the view's own domain passed. Where that domain has no ungranted actor, the lowest-named declared one is read as before.
- In the terminal renderer a row action's inline confirm is addressed by the row key the view and `ess ui test` use (the section's read `key`, else its `live.match`, else `id`), so `rows/<key>/row_actions/<action>/confirm/overlay` reaches the open confirm of a view keyed by `reads.key`; it was keyed by `live.match` or `id` alone, and on a view without `id` the confirm on screen was reported as not open (story:a-row-actions-confirm-is-addressed-by-the-views-key).
- In the terminal renderer a record's actions see the row the record shows, as the draw and the React target already did: a `row.<key>` bind sends the row's key, and an action whose `visible:` guard reads the row acts; the key that ran the action held no row, so the bind sent `null` and a guarded action did nothing (story:a-record-action-in-the-terminal-renderer-sees-its-row).
- In the React target an `account_menu` entry with `sets` changes the named state and one with `navigate` changes the route, run as any action runs them; the entries kept only `name`, `label`, `opens` and `does`, so a theme switch in the account menu did nothing. `ess ui check` refuses, as `account_menu_keys`, an account menu entry key a renderer drops: any key but `name`, `label`, `opens`, `does`, `sets` and `navigate` (story:account-menu-entries-keep-sets-and-navigate).
- `ess ui check` refuses, as `account_menu_keys`, an account menu entry that does not read as an action, the terminal's own reading of it (no `name`, `navigate` written as a page name, `sets` written as a scalar), naming the entry and why; a renderer dropped such an entry whole without a word (story:account-menu-entries-keep-sets-and-navigate).
- `ess ui check` refuses, as `account_menu_keys`, `sets` declared beside `does`, `navigate` or `opens` on one account menu entry, which both renderers ran instead of the state change (story:account-menu-entries-keep-sets-and-navigate).
- The React target refuses an account menu entry that does not read as an action, naming it, instead of drawing it without its `sets` and `navigate` (story:account-menu-entries-keep-sets-and-navigate).

## [0.83.0] — 2026-11-02

### Fixed

- The interpreted target appends `null` for an absent or `null` element of `{append: input.<field>}` over a `List<Optional<T>>`, as generated Rust and Go already append `None` and `nil`, and synthesis expects that `null` in the view row; it refused the command as unsupported. An element over a list of required elements is unchanged.
- A synthesized binding refusal scenario (`<binding>/binding/refusal/<outcome>`, a refusal the binding's policy drops, escalates or retries a bounded number of times) compares the identity fields of the trigger's event with the instances its invocation was sent, as the other binding scenarios do since 0.82.0, and with each id it was sent as a literal for a field of an entity's identity type, such as the id a trigger naming no related row is sent; also where it sends another publisher of the event, or a trigger naming a row arranged so the predicate refuses it. It expected that event by shape alone, so a target publishing a wrong id there passed. The suite bytes of seven fixture models move (`binding-every-publisher`, `binding-every-publisher-renamed`, `binding-into-updating-command`, `binding-refusal-policy-swapped-caller`, `caller-binding-refusal/attr`, `caller-binding-refusal/plain`, `predicate-refusal-policy-arranged-row`).
- A command guarding on a row set beside rows its input names (`ess/32`) is witnessed on every refusal order: a refusal over a named row that also carries a `when:` is held beside the row set's rows with a send that holds that `when:` (one row named twice where it equates two inputs), and on its related row alone where no such send stands, so its row-set branch is no longer refused; a row-set refusal is held beside a later refusal whose `when:` compares the named rows, laying the selected row through a creator sent one row twice where only that lays it; a `forall` on the accepting branch is held on a selected row the `forall` passes, and its default refusal on a selected row naming the send's own rows, so a target refusing on any selected row fails, at `ess/31` too (story:row-set-beside-named-rows-suite-tells-every-order-apart).
- The arranged half of an input refusal on a command that addresses an existing record, where no identity view shows the arranged row, tells the arranged state apart from every other state: where the first branch addressing the record from that state runs from other states as well, it sends the shortest sequence of sends a bounded search finds that tells them apart, extended one send at a time past it where the bound stops the search first, drawn from the command's branches and from other commands whose input names only that record (an input of the identity's plain type that no branch uses as a record, such as a free-text reason, names none), a `wrong_state:` refusal among the answers, so a target that moves the record on refusal between two states that branch runs from fails it; such a target passed. Where the sends leave a state untold, also where valid sends exist but none tells a state apart, the scenario is withdrawn and refused as `ESS-SYNTH-001` naming the arranged state and the states left.
- An input refusal beside held-state branches, on a model with no identity view, reads the record back after each held-state send through sends from that state that tell it apart from every other state, the command's own branches first and its held-state refusals among them, so a target that moves the record on refusal and publishes nothing fails it; it required only the error and no event, and such a target passed. Where no send from a held state has a valid input the scenario is withdrawn and refused as `ESS-SYNTH-001` naming every branch tried, and where the sends leave a state they cannot tell apart, naming the states. A model with an identity view keeps its suite bytes; the test model `occurrence-clock-offers.yaml`, which has none, moves its suite bytes: its `AcceptOffer/outcome/malformed` scenario reads the offer back in each of its three states, its scenario count and refusals unchanged.

## [0.82.0] — 2026-11-01

### Fixed

- Synthesized binding scenarios (flow, mapping, delivery, on-failure, a bounded retry's attempts and final failure, an unbounded retry selected per refusal, and a condition's negative witnesses) compare the identity fields of the trigger's event with the instances its invocation was sent or the row it acts on holds, also where the binding arranges a row before it, as command scenarios do since beyond10x/ess#273, so a target that publishes another identity in the event fails them; they passed it. A model whose binding triggers carry no captured instance into their event keeps its suite bytes.
- The arranged half of an input refusal on a command that addresses an existing record, where no identity view shows the arranged row, sends after the refused send a valid input for that record of the first branch that addresses it from the state it was arranged in, and requires that branch, so a target that moves the record on refusal out of every state that branch runs from, or otherwise changes what it answers, and publishes nothing fails it; it required only the error and no event, and such a target passed. A move between two states that branch runs from is still not seen. Where no such branch has a valid send, the scenario is withdrawn and refused as `ESS-SYNTH-001` naming the branches tried (beyond10x/ess#209). A model with an identity view keeps its suite bytes.
- `ess specify validate` on a specification of several files names the file a refusal was read from, where it named `<document>` whenever the refused declaration's name was written in more than one file, as a name declared in two files is: a refusal made while a file is read is cited in that file, and one checked after assembly in the file of the copy assembly kept, which is the second when the first does not convert; a name written twice in that one file names the file and no line. The library's `Specification::assemble_traced` and `resolve::diagnose_traced` return and read that record; `diagnose_locating` is unchanged.

## [0.81.0] — 2026-11-01

### Fixed

- `ess generate types` realizes an `Optional<Binary64>` field declared `presence: null_when_absent` or `omitted_or_null`, in a declared struct and in a command's input or response root, as Rust and Go: its Binary64 location is the number member of the field's `anyOf [number, null]`, where it was the property and realization was refused as `model_binary64_layout`. The TypeScript report names its `model_binary64` obligation at that member.
- The published document schema (`schemas/generated/ess.schema.json`) admits a binding's name written `id:` and a component's written `component:`, the aliases the parser already reads, each with the same charset as `name:`; it refused every document that spelt a name that way. Writing both spellings, or neither, is refused, as the parser refuses it. Parsing is unchanged.
- Synthesis no longer sends a `when_related:` branch for a related row that only a step setting off a binding selects, where that binding's command writes a field or the state the guard reads, or removes the row: the model interpreter runs the binding before the send and answers another branch. Such a row is passed over for one no binding rewrites, and where none is found the branch is refused as `ESS-SYNTH-003` naming the step, the binding and the command it invokes. A model whose bindings write nothing a related guard reads keeps its suite bytes.
- A `when_related:` command whose input is chosen for an external branch, where the precedence plan reads the related row's `exists: false` before the addressed row's existence or held state (`ess/22` with `wrong_state:` beside an external branch, and under exchanged phase orders), sends its unknown-identity scenario and its held-state refusals beside a present related row that selects the first branch read after that phase, where it sent a reference no row carries and the target answered `exists: false` instead of the refusal. A model with such a command and no `wrong_state:` (in this repository `claim-search/related.yaml`) moves its suite bytes: its held-state refusals, which assert only that the command is refused, now name a present row, so the held state is what refuses them; every other model keeps its bytes.
- A wrong-state scenario of a command reading stored fields is sent to a row its moving branch's own `when_subject:` holds on, where the default would otherwise answer without moving, and to a row holding a value in every field read by the stored guard of a sibling moving from another state, which an absent field leaves unknown and so stops selection before the wrong-state answer; where no reachable row serves, the scenario is refused as `ESS-SYNTH-003` naming the guard.
- `ess generate types --root <command>.response` on a command that declares no response is refused as `unknown_root`, naming the command and saying it declares no response, as `--all-commands` leaves it out, where it generated an empty object type.

## [0.80.0] — 2026-11-01

### Added

- `ess generate types` takes `--http <binding>` (and `--refines`), compiled as `ess generate --kind openapi --http` compiles it (beyond10x/ess#656). Under it each `<command>.input` is the request body the bound OpenAPI document publishes, without the fields its route carries in the path, so the Rust, Go and TypeScript types decode that body; a command whose route publishes no body (encoded `query`, or every field in the path) has no input root: `--root <command>.input` is refused as `unpublished_body` naming the command and why, and `--all-commands` leaves it out. Responses and view rows are unchanged, and without `--http` every generated file keeps its bytes.

### Fixed

- `ess generate types --names short` combines with `--all-commands` and `--all-views` (beyond10x/ess#409): a command's input or response and a view's row are named by their owner's last segment and the member, `demo.notes.Create.input` as `CreateInput` and `demo.notes.ByOwner.row` as `ByOwnerRow`, where every input shortened to `Input` and every row to `Row` and two commands or views were refused as `short_name_collision`. Declared type and event short names are unchanged, and two commands of one name in two domains are still refused, naming both.
- Entity Runtime lowering no longer drops the `invariants:` and `prefix:` of a command input's type unless every accepting branch stores the input in a field of that type: an update holds them as operation preconditions over `$args.input.<field>`, lowered as a guard is, so an ordering over a `Timestamp` becomes `before`/`after`; a creation, which has no precondition in entity-core, and an ordering over text, which entity-core cannot decide, are refused as `InputInvariantUnsupported` naming the input.
- A `when:` guard on the identity input of a row a branch is sent for, below a non-creating `unknown_instance:` or on the subject the branch acts on, is decided on the identity of the row the scenario arranges, a compound guard by its identity parts: the row's creator is steered onto an identity that keeps the branch, and where none does the branch is refused as `ESS-SYNTH-003` naming the guard, where the scenario was sent a row of another identity and the target answered another branch. A related row's boundary run that would create a second row under the identity such a guard steers it onto gives way to the next branch answering there, where the whole scenario was refused as `ESS-SYNTH-001`. A boundary run that sends such an identity input another value, or after a `deletes:` branch removed the row, is sent a row of that identity, or is refused naming the guard and not sent, where it was sent an identity no row carries and the target answered `unknown` (beyond10x/ess#645, beyond10x/ess#693).

## [0.79.0] — 2026-11-01

### Added

- From `ess-scenario/6` an authored claim may name one member of a nested value by its dotted path, `checkpoint.checkpoint_id: cp-1`, in an act's `response:`, an event's `payload:`, an error's `fields:` and a view row's `contains`, `excludes` and `at`; each path is compared alone, through `Optional` and newtypes, and the members it does not name are not read (a downstream report). A path naming no member is refused as `ESS-AUTHOR-013` with the full path; a path through a list, map, union, enum or primitive, a reference at a path, and a path in `input:`, `setup:`, `caller:` or `params:` are refused by name. Below `ess-scenario/6` a dotted key is refused as an undeclared field, its help naming `ess-scenario/6`.
- From `ess-scenario/6` an act's literal input that its declared type refuses, at any depth (an `alphabet:`, `prefix:` or invariant of the field's type, or of a member's or element's), is refused as `ESS-AUTHOR-015` naming the field and the constraint: a generated decoder refuses such a value before the command runs, so the act's outcome is one no implementation reaches (a downstream report, 2026-10-31). Below `ess-scenario/6` the input is checked for its shape only, as before, so every document that compiled keeps compiling.
- Suite pair `ess-conformance/62` (ordinary) and `/63` (coverage): a response observation's `expected` may name a nested member by its dotted path. Cumulative over every major below; Rust, Go and TypeScript run both, older readers refuse them by version, and every reader refuses a response member path under a lower major. Event, error and row paths compile to suite/26 dotted keys, a path ending at a struct as its leaves, so those suites keep their format; a suite without a response path keeps its format and bytes.
- A model that reaches a `Binary64` in an entity's fields, a command's input or response, an event's or error's fields, or a view's fields or row shape now synthesizes, authors and runs a conformance suite at `ess-conformance/62` (coverage `/63`) instead of being refused (a downstream deployment's report). Synthesis witnesses the `n`-th instance as `n + 0.5`; Rust, Go and TypeScript compare a `Binary64` in a retained result or a complete subject by its nearest binary64 under IEEE equality (`-0` equals `0`), and a token with no finite binary64 image (`1e400`) is refused by name. TypeScript now reads a number in a view row, an error's fields, an event's payload or an invocation's input as Rust and Go do: an integer exactly, any other number by its nearest binary64. An authored `Binary64` literal of magnitude 2^53 or more is refused as `ESS-AUTHOR-015`, because those untyped positions compare an integer exactly. A suite labelled below `/62` that records a `Binary64` is refused at each record as `UnsupportedPrimitive`, "a Binary64 value requires suite/62 or /63". A `Binary64` reached through an entity identity, a view parameter, an actor attribute, a binding or a conversion is still refused (`ESS-AUTHOR-036`, whose help now names the carried positions), and the browser player, the mutation audit and whole-system code generation still refuse every `Binary64`. A model without a reached `Binary64` keeps its suite format and bytes.
- An authored scenario that repeats a key in any mapping it reads as a map (input, caller, fields, payload, params, contains, excludes, response, or a mapping inside a literal), or two keys that differ only in YAML type (`1` and `"1"`, `true` and `"true"`), is refused as `ESS-AUTHOR-047`, naming the mapping's path, the key, and the mapping's line and column. Before, the map kept the last value without a word. Rust, Go, TypeScript and browser coverage readers record it as `candidate_not_emitted`.

### Fixed

- A partial nested literal in an act's `response:` is refused as `ESS-AUTHOR-014`, naming each member it leaves out at its path, at every scenario header, where it was `ESS-AUTHOR-001` reading `invalid_input`; the help says a nested value is compared whole and names the path form (a downstream report).
- Synthesis writes both branches of a `!=` or `==` guard that compares a text, `Uuid`, `Timestamp`, `Duration` or `Bytes` input, or a struct member a structured example reaches, with the value its `example:` holds: the leaf is tried at its own witness beside the example, at the next instance's where the example is that witness, and at a value its type admits where its invariants refuse the witness, where no candidate refuted the comparison and the outcome was refused as unsatisfiable. A model without such a guard keeps its suite bytes.
- Synthesis witnesses an input-guarded refusal beside held-state branches whose guards cover every value of another input, with no default branch: such a refusal answers before the held state and every accepting branch, so its witness is no longer required to miss their guards, where it was refused as `ESS-SYNTH-003` (a downstream report, 2026-10-31). A target that looks the row up before checking the input answers the wrong error and fails the scenario. A suite whose refusals were witnessed keeps its bytes.
- Synthesis witnesses each byte-length child of an `any` over several text inputs whose type declares an `alphabet:` without wide characters: the long-text candidates are built from characters the alphabet admits, so the search bound is no longer spent on texts the type refuses, where the child was refused as `ESS-SYNTH-022` (a downstream report, 2026-10-31).
- Synthesis arranges the addressed row first for an accepting branch that the precedence plan reads after a non-creating `unknown_instance:` refusal, so its send names a stored row; where no creator can store it, the refusal is `ESS-SYNTH-004` by name (beyond10x/ess#645, beyond10x/ess#693).
- A `when:` guard on an input that a `when_related:` guard reads its row through is decided on the identity of the row the scenario sends, not on a candidate literal the send then replaces.
- A reader that addresses a parent row and reads its child rows through a row set keeps its accepting scenario where the children's creator refuses a parent whose stored fields disagree with its input; the rows are created under the addressed subject. An `each:` deleter's `affects:` segment picks its input on its arranged subject, as the plain segment does.
- A moving `affects:` entry whose rows' creator also reads a related row through an input the filter does not bind is witnessed beside a row of its own, where it was refused as `ESS-SYNTH-001`.
- The generated Rust `whole_number` and Go `wholeNumber` refuse a byte that is not a digit where a digit belongs and an empty digit group, so a number outside the JSON grammar no longer decodes. The generated Rust `integer_at` and Go `integerAt` read a JSON number whose exact decimal value is a whole number in `i64` range as an Integer whatever its spelling (`3.0`, `3e0`, `30e-1`), as the published schema already admits; the decision is made on the decimal digits, never through a float.

### Changed

- A refusal guard that only inputs outside their declared type meet (outside its `alphabet:`, `prefix:` or invariants) is refused as `ESS-SYNTH-003` naming the field, the type and the constraint, and saying that such an input is refused before the command and never sent. The predicate reference shows how to refuse a text holding anything but printable ASCII without a pattern (a downstream report, 2026-10-31).

## [0.78.0] — 2026-10-31

### Added

- From `ess/33` an input whose type is a struct (open or closed), a `Map<…>` or `Json`, through any newtype or `Optional`, may carry an `example:`, and synthesis sends it at the plain instance (a downstream report, 2026-10-30). The example is held as a precondition literal is; an open struct's undeclared members are admitted and sent as written, in list example elements and precondition literals too, and a `Json` example is any value but `null`. A struct example reaches synthesis through its declared members, so a guard on one keeps the scenario that refutes it. A union example stays refused. Below `ess/33` each keeps its refusal, its hint naming `ess/33`; a model without such an example keeps its IR and suite bytes.
- An entity may declare `provided: true` from `ess/33`: the deployment holds its rows, and no command of the specification need create one. Below `ess/33` the key is refused as `unsupported_format_version` naming `ess/33`, and a model without it keeps its IR bytes. `ess verify diff` reports adding or removing the marker as an unclassified change, which the default gate fails (a downstream report, 2026-10-30).
- Synthesis sends a provided row where a `when_related: {via: input.<field>}` guard reads one that no declared outcome creates: the scenario resolves an entity fixture `{name, type, entity, state}` before execution and sends its identity, and the `exists: false` branch is sent a fresh identity. Such a suite is `ess-conformance/60` (ordinary) or `/61` (declared coverage); every other suite keeps its format and bytes, and every reader refuses an entity fixture under a lower major. A subject, an owner or a view population that needs a provided row nothing creates, and a guard over a provided row's fields, are refused by name; no decoy row stands beside a provided one, which the synthesis notes say.
- The interpreted target answers an entity fixture by creating a row of the entity, in the state the fixture names, before the scenario begins, so `ess verify conform run --target interpreted` passes both branches of a related guard over a provided row; a type-only fixture stays unsupported there.
- The generated Go and TypeScript conformance runtimes admit an entity fixture from `ess-conformance/60` and pass its `entity` and `state` to the provider (`FixtureField` in Go, `FixtureField` in TypeScript), which answers the identity of a row of that entity resting in that state; under a lower major the keys are refused as unknown.
- From `ess/33` a lifecycle transition may carry a one-line `summary:`, and a lifecycle state may carry one in its mapping form, `{name, wire?, summary?}` (a downstream report, 2026-10-30). A state's summary is the summary of its variant of `<Entity>.State`; guards, `moves:` and suites keep naming states and moves by name, and Entity Runtime lowering refuses a state only for a wire spelling. Below `ess/33` either is refused as `unsupported_format_version` naming `ess/33`; a lifecycle without one keeps its IR bytes. `ess verify diff` reports a moved state summary as the state enum's `variant-summary-changed` and a moved transition summary as `transition-summary-changed`, compatible, in `ess-diff/22`.

### Changed

- A flat `summary:`, `wire:`, `display:` or `code:` on a named type is refused naming the spelling that reads it, `naming: {summary: …}`, rather than as an unknown field of the type's kind. A state written `{name: …}` with nothing beside its name is refused naming the bare form.
- In the `ess-domain` library, `Transition` gains `summary`, and `RawState::Spelled` holds `wire: Option<String>` and gains `summary`. In the `ess-diff` library, `EntityChange` gains `TransitionSummaryChanged`.

### Fixed

- The interpreted target admits the members an open struct (`undeclared_fields: ignored`) does not declare in a command input, at every format, where it refused them as undeclared (a downstream report, 2026-10-30).
- `fixture_inputs:` is refused as `unsupported_construct` over every input a guard reads, not only over an input guard's own paths: the identity a `when_related: {via: input.<field>}` guard reads, an `all:` element's included, and an input a related row's `predicate:`, a row set's `where:` or `forall:`, or a `when_subject:` predicate compares. Such a binding validated before, so a value the target's provider chose decided the branch synthesis meant to witness (a downstream report, 2026-10-30).

Language: 0 general, 3 one-to-one, 0 part (general share 0%; cumulative 16%).

## [0.77.0] — 2026-10-29

### Added

- An `ess-http/1` route may declare `alike:` groups of outcomes whose answers are equal, so two outcomes share a status and body instead of being refused as ESS-HTTP-025; OpenAPI writes one response naming every member in `x-ess-outcomes` (beyond10x/ess#652). A group is still refused when the wire tells its members apart, including error objects whose errors carry different fields and a header reading `error.wire` over different error wire names.
- An outcome may answer a `String` response field as `text/plain` with `encoding: text` (beyond10x/ess#673).
- `ess-http/1` routes may declare their own `refusals:` (on that route in place of the top-level ones), `empty.body` (`none` or a literal object), and `body: array` for a view that is not paged; OpenAPI and the Rust and Go servers write all three, and existing bindings keep their bytes (beyond10x/ess#673).
- OpenAPI import admits open objects, the empty and `true` schemas as JSON values, and a nullable `anyOf`/`oneOf` pair as an optional value; the import envelopes stay `/1` (beyond10x/ess#647).
- `ess generate schema types-bundle --integer-format-widths` realizes `int32`/`int64` formats at native width in every target (beyond10x/ess#648). It is off by default and the default output is unchanged; with it, the TypeScript report leaves the format range to the consumer (`typescript_integer_range`).
- `ess generate types` takes `--declared-field-order` for Rust, Go and TypeScript and `--rust-box-only-recursion` for Rust (beyond10x/ess#661). The first emits a model type's fields in the order the specification declares them, so Rust also encodes members in that order and a derived `PartialOrd`/`Ord` compares them in it; a bundle carries no declaration order and is refused. The second holds a named type by value and boxes a reference only where it closes a cycle of by-value fields, such as `Optional<Self>`; a reference inside a `List` or `Map` is not boxed. The report's configuration records each option given. Without them the generated bytes and the report are unchanged.

### Changed

- `ess specify validate` refuses a `when:` branch whose input guard implies the guard of an input-guarded refusal the precedence order answers before it, equal guards included, as `unreachable_branch` at the later branch, naming both branches and both guards in the ESS-SYNTH-003 wording (beyond10x/ess#702). Implication is decided by the finite prover; where it declines a guard, validation stays silent and synthesis keeps ESS-SYNTH-003.
- In the `ess-http` library, `Empty` is no longer `Copy`, `Route` and `RouteSpec` gain `alike` and `refusals`, and `ViewBody` gains `Array`. In the `schema-contract` library, `TargetConfiguration::Typescript` becomes a struct variant, the Rust, Go and TypeScript configurations gain `declared_field_order`, and `RustOptions` gains `box_only_recursion`.

### Fixed

- Rust and web synthesis no longer refuse a command whose response field shares a name with an input field; the response is its own struct and now its own field scope (beyond10x/ess#659). A collision between two fields of one struct now names the remedy that works, a rename that keeps the wire spelling with `naming: { wire: … }`. Two response fields with the same wire name are now refused as a `wire-collision` instead of being encoded as one JSON member written twice.
- `ess verify conform mutate` scores a `precedence-swap` of two input guards no input selects together as `equivalent` (`unsatisfiable_guard`), and the reason names the contradicting part (beyond10x/ess#703). This now also holds when an `Optional` input is compared with two literals, when pinned values contradict beside an ordering, a text match or other conjuncts, when enum attributes or a membership list rule it out, when every alternative of an `any:` contradicts the other guard, and when the whole overlap exceeds 64 combinations. An enum input compared only by equality or membership is decided over the variants its guard names plus one stand-in for the rest. Guards that can both hold, or where one holds while the other is unknown, keep their scoring.

## [0.76.0] — 2026-10-29

### Added

- `ess-http/1` routes may declare `operation_id`, published as the OpenAPI `operationId`, and a binding may declare `servers` per `reached_by: network` component, published as that component's document `servers` after `info` (beyond10x/ess#653). They are refused with `ESS-HTTP-032` and `ESS-HTTP-033`; a server URL must name a host, so an authority that is only a port, or an IPv6 address left unclosed, is refused. A binding without them keeps its IR and OpenAPI bytes.
- `format: ess-composition/5`: a conformance end may name an `event`, an `error` or a `command` with `part: input | response`, and the payload is compared as a struct against another payload or a struct type (beyond10x/ess#664). `ess-composition/1` to `/4` refuse the new keys as unknown fields and keep their bytes.
- Under `ess-composition/5` a type conformance also compares newtype `alphabet`, `prefix` and invariants, struct invariants, and enum variant attributes with their values (beyond10x/ess#671). Invariants compare as sets of parsed conditions, so spelling, order and grouping do not matter, and an alphabet compares as a set of characters. `reader: true` admits a wider alphabet, a shorter prefix, and a subset of the invariants and attributes. Contract roles never compare constraints, and `/2` to `/4` results are unchanged.

### Changed

- A `defined(x)` / `not defined(x)` pair of branches over one Optional value is proved exhaustive without a default, whether `x` is an input (`when:`), a stored field (`when_subject:`) or a related row's field (`when_related:`) (beyond10x/ess#644). Such commands were refused as ESS-COMMAND-005 and now validate. A missing or overlapping case is named as `x = absent` or `x = present`. A `when: not defined(<via>)` branch covers an absent Optional `via: input.<field>` reference without a default. A value comparison on the same path, and a `when_subject_state:` partition, still need a default.
- In the `ess-composition` library, `TypeBinding::declared` now returns `Option<&DeclaredTypeRef>`, and `ConformanceEnd`, `CommandPart`, `TypeBinding::{event, error, command, end}` and `CompositionSpec::with_payload_conformances` are new. In the `ess-domain` library, `Case` has a new field `presence`, and `FieldCase` has new fields `fields_presence` and `input_presence`.

### Fixed

- An entity's JSON Schema document, and its `x-ess-entities` entry in OpenAPI, now publish the entity's invariants verbatim under `x-ess-invariants` (beyond10x/ess#688). An `Integer` comparison on one of its fields becomes `minimum`, `maximum` or `const` on that property, as a struct's already does. Command inputs, events and view rows that carry the same fields gain nothing.
- A `Binary64` comparison with a numeric literal, on a newtype's value or on a struct or entity field, now becomes `minimum`, `exclusiveMinimum`, `maximum` or `exclusiveMaximum`; `==` becomes `minimum` and `maximum` (beyond10x/ess#687). A literal that is not the shortest spelling of its own binary64 stays only in `x-ess-invariants`. A bound of magnitude 2^53 or more publishes the integer at the edge of what rounds into range, so a payload the model rounds onto the bound is not refused.
- A `.count` bound against an integer literal is now published as `minLength` and `maxLength`, and `==` publishes both (beyond10x/ess#685). This covers a `String` newtype's `value` and a top-level `String` field of a struct or entity, Optional included, and the mapping form `{gte, lte}`. `utf8_bytes`, `!=` and a newtype-typed field stay in `x-ess-invariants`. The types-only realizer reports a newtype's length once, in the mapping form as in the written-out pair.
- `distinct:` over a list of scalars is now published as `uniqueItems: true` (beyond10x/ess#686). When the element may be null, through a newtype too, the list is checked only while it holds fewer than two nulls. With `by`, an enum or `Boolean` key gives one `contains` per variant, each with `minContains: 0` and `maxContains: 1`, inside an `allOf`; an element that lacks the key is not counted. An open key, or an Optional member on the key path, stays in `x-ess-invariants`. Rust, Go and TypeScript realize such a struct with one obligation, and a bundle carrying `contains` is still refused.
- The OpenAPI document of a component not declared `reached_by: network` now says, in its first `info.description` paragraph, that no request reaches its paths (beyond10x/ess#651). Its paths are unchanged.
- A `when_subject:` predicate that reads the identity addressing the row (`parent_id == input.parent_id`, `defined(parent_id)`) is still refused as ESS-COMMAND-003, and its hint now names the input the outcome's `instance:` gives (`input.<instance>`) and the idiom that replaces it: drop `when_subject:` from the update and answer an identity no row carries with an `unknown_instance: true` branch (beyond10x/ess#643). Such a command no longer also draws ESS-COMMAND-005 for the same cause; an open guard on another branch still draws its own.
- `reference_outside_component` now names the domain and service that declare the name, and the fix for its kind: which component exports it (including through `accepts`), publishes or raises it, or what to add to the selected component (beyond10x/ess#665). Under `ess-composition/1` it offers no `owns` edit.

## [0.75.0] — 2026-10-28

### Changed

- In the `ess-conformance` library, `Note::CrossCallerUnswapped`'s `reason` is now a `String` and the variant has a new field `mixed: bool`, and `ChangedRowCause` has a new variant `SetMoveOnly`.

### Fixed

- The workspace compiles on its declared `rust-version` (1.85) again, as an adopter's MSRV job reported against 0.72.0. Two borrows in `ess-conformance` only rustc 1.88 accepted are now bound to locals, and `Cargo.lock` holds instability 0.3.10 and darling 0.20.11, which ratatui reaches, instead of releases that need rustc 1.88. A new `msrv` CI job checks every target with the toolchain `rust-version` names, and `Gate` needs it. `Cargo.lock` does not travel with the crates: a consumer on rustc 1.85 that resolves its own lock may need the same two pins (`cargo update -p instability --precise 0.3.10` and `cargo update -p darling --precise 0.20.11`).
- `ess verify conform synthesize --synthesis-seed` now says when a seed cannot serve a refusal of a set move's filter (`instances:` or an `affects:` entry), as an adopter reported against 0.74.0. The refusal is still ESS-SYNTH-001 and keeps its cause. It now names each selected seed row of the filtered entity and says that seeds do not serve a set move's filter, and its help points to an authored scenario (`ess-scenario/1`). Before, a seeded run printed the unseeded refusal and recorded the seed as selected and never applied. The `--synthesis-seed` help names the two obligations a seed serves. Without such a seed row the refusal keeps its text, and suite bytes change only in the refusal message.
- A per-row binding refusal (`ChangedRowUnarranged`) and an `affects:` entry refusal now name a state that only a set move reaches, with the same help as the `instances:` refusal of 0.74.0. Before, they gave the remedy for a filter key that no input writes. A refusal whose filter is unmet in every state keeps its text. Codes, occurrence counts and synthesized suites are unchanged.
- A seeded scenario on a model whose actors carry caller attributes now carries a `CrossCallerUnswapped` note when it is not run again with the callers swapped or reversed. The note names the seed rows it establishes and the rows that fix the caller of its seeded run. A seeded scenario sent as one caller is noted as running once without that run, not as retaining a mixed-caller witness. Suite bytes are unchanged.

## [0.74.0] — 2026-10-28

### Changed

- `ess verify conform synthesize --synthesis-seed` now admits seeds for a model whose actors declare caller attributes, as an adopter reported against 0.69.2. Before, every such seed was refused as `caller-model`.
  - A seed row field that only a caller-attribute branch writes gives the seeded run its caller. Every actor that declares that attribute gets the same caller.
  - A field that another branch writes from an input implies no caller. Rows holding different values of such a field are admitted.
  - A row that needs two values of one attribute, or leaves such a field empty, is refused as `caller-contradiction`, and the refusal names the field.
  - In the `ess-conformance` library, `SeedAdmissionError::CallerModel` is replaced by `SeedAdmissionError::CallerContradiction`.

### Fixed

- A binding whose trigger event two commands publish now gets its flow, delivery and refusal scenarios when either publisher can witness it, as an adopter reported against 0.69.2. Synthesis tries every publishing branch, commands in name order and branches in declaration order, and uses the first that witnesses the binding. Before, it used only the lowest-named command, so renaming a command could turn those scenarios into ESS-SYNTH-010 refusals.
- A binding whose trigger publishes its event once per changed row now gets a selected row arranged before the trigger. Before, its synthesized mapping scenario failed the interpreted target with "the command published no events". Where no such row can be arranged, the binding is refused as ESS-SYNTH-010, and the refusal names the trigger's row. Where those rows can rest only in a state a set move reaches, the refusal names that state and the set move.
- A set move (`instances:`) whose rows can rest only in a state that another set move reaches is still refused as ESS-SYNTH-001. The refusal now names that state and the set move, and its help suggests a single-row transition into the state or an authored scenario. It does this only where the filter selects rows in some state; otherwise the refusal keeps the filter's own cause. Synthesized suites are unchanged.
- A model whose acting actor declares a caller attribute keeps its binding refusal scenario, as an adopter reported against 0.69.2. The 0.73.0 caller-pass format fix answers it, and a named case now pins it.

## [0.73.0] — 2026-10-28

### Fixed

- A binding into a set effect that publishes once per changed row, `each: changed`, whose filter key names another entity's row now gets its flow, delivery and failure scenarios, as an adopter reported against 0.69.2. That covers four cases: the trigger addresses that row, the creating command refuses it missing (`exists: false`), the creating command copies a field of it (`{related:}`), or the trigger publishes a literal for the value written. Synthesis arranges the row in each case. Before, they were refused as ESS-SYNTH-010, "no row its filter selects can be arranged before the trigger", with help asking for conditions that already held. A refusal that remains names the one condition that stops it, and its help asks only for that.
- A row-set guard, `when_related: {entity:, where:, exists:}`, over an entity a binding writes is no longer refused as ESS-SYNTH-001, "a step of the scenario changes rows of the selector's entity", when no step of the scenario sets that binding off, as an adopter reported against 0.69.2. Rows become unfollowed only from the step that publishes the binding's trigger, directly or through a chain of bindings, or from the start for a periodic binding.
- A per-refusal failure policy on a predicate refusal, `when_related: {via: input.<f>, predicate: …}`, is now witnessed, as an adopter reported against 0.69.2. Synthesis arranges a row the predicate refuses before the trigger, as it already did for a missing row under `exists: false`. Before, it was refused as ESS-SYNTH-010, "cannot be forced". An arrangement is not used where one of its steps sets off another binding that changes the refused row's entity. Where no such row can be arranged, the refusal's help points to an authored scenario and no longer suggests declaring the refusal `external:`. An unbounded `retry` of a predicate refusal keeps the refusal "cannot be forced".
- A model whose actors carry caller attributes no longer withdraws its binding refusal scenarios as ESS-SYNTH-001, "requires suite/36 or /37": the caller pass now chooses the suite format from the model, as the origin pass does.
- A deleting command's `affects:` rows are now arranged past a creator branch guarded by a predicate over the related row's stored fields, `when_related: {via: input.<f>, predicate: …}`, whether that branch emits an event or names an error, as an adopter reported against 0.71.0. Synthesis arranges the related row with a value that refutes the predicate. Before, the command was refused as ESS-SYNTH-001, "created only by `<Creator>/<branch>`, which no arrangement takes". Models that synthesized before keep their suites.
- A binding's trigger guarded on its own input by a bare path, such as `when: grant_id != "g-1"`, is now kept on its branch when synthesis re-sends it naming an arranged row. Before, the guard was not counted as a read of that input.

## [0.72.0] — 2026-10-27

### Fixed

- A one-time response's disclosure cell now composes a follow-up whose set effect selects rows by a stored field pinned to an input, `instances: {where: <field> == input.<x>}`, when the follow-up sends a value for that input that the origin's run never sent and arranges a row the effect selects, as an adopter reported against 0.69.2. Before, the cell was refused as ESS-SYNTH-001, "the follow-up assertions cannot compose with the retained origin state". A set effect that could still select the origin's rows, or whose run arranges no row it selects, stays refused, and the refusal now names its filter.
- A binding whose invoked command updates the row the trigger acted on and chooses its branch by a `when_related:` guard over another row now gets its flow, mapping, delivery and refusal scenarios, as an adopter reported against 0.69.2. Synthesis arranges the related row before the trigger and sends the trigger naming it where the trigger keeps its branch, as it already did where the command acts on no row of its own. Before, they were refused as ESS-SYNTH-010, "an input the event fills". Where the guard still cannot be followed, the refusal names the guarded branches, the related row and its input.
- A binding whose invoked command chooses its branch by a set guard, `when_related: {entity:, where:, exists: true}` beside a default branch, now gets its flow, delivery and failure scenarios, as an adopter reported against 0.69.2. Synthesis arranges the rows the guard selects before the trigger, as it already did for a `via:` guard. Before, they were refused as ESS-SYNTH-010 with help asking to declare the default branch `external:`, which validation refuses with ESS-COMMAND-005. Where no such row can be arranged, the refusal now names the set guard, and its help asks for the trigger to copy the input the guard reads, or for an authored scenario.
- A binding whose trigger refuses the same missing related row as the invoked command, `when_related: {via: input.<f>, exists: false}` on both, now gets its `binding/flow` and `binding/delivery` scenarios, as an adopter reported against 0.69.2. Synthesis creates the related row, then sends the trigger naming it. Before, both were refused as ESS-SYNTH-010. The `binding/refusal/<missing>` cell stays refused: no trigger event reaches it, and the refusal names the trigger's guard as the reason.

## [0.71.0] — 2026-10-27

### Fixed

- A set update whose filter compares a field with an input, `instances: {where: <field> == input.<x>}`, now gets its scenario when the command creating those rows copies a value from the related row that input names, `{related: {via: input.<x>, field: …}}`, or refuses when that related row is missing, `when_related: {via: input.<x>, exists: false}`, as two adopters reported against 0.69.2. Synthesis creates the related rows first and the selected rows naming them, and sends the update naming one. Before, it was refused as ESS-SYNTH-001, "no three rows the filter selects", with help asking for the filtered field to be written from an input, which it already was. Where no related row can be created, the refusal now says so in its own words and help. A model whose rows are arranged without a related row keeps its suite bytes.
- A set update that writes a field its rows' creator also writes from an input now gets its scenario, as an adopter reported against 0.69.2. Both commands were sent the same value, so no selected row changed and the update was refused as ESS-SYNTH-001; synthesis now arranges rows holding a value the update changes, trying further inputs where the update writes from its input. Where every selected row would still hold the written value, the refusal says so.
- A deleting command whose `affects:` rows are created only by a command with a not-found branch, `when_related: {via: input.<field>, exists: false}`, that emits an event instead of naming an error now gets its scenario, as an adopter reported against 0.69.2. Synthesis creates the related row and opens the rows naming it, as it already did where the branch named an error; a row that exists never takes that branch, whatever it answers with. Before, the command was refused as ESS-SYNTH-001, "created only by …, which no arrangement takes". A model whose not-found branch names an error keeps its suite bytes.
- A binding whose invoked command reads a related row through an input the binding fills across a declared conversion now gets its flow, mapping, delivery and refusal scenarios where the conversion joins two newtypes over one representation and neither declares an alphabet, prefix or invariant, as an adopter reported against 0.69.2. Synthesis creates the row and sends its identity through the conversion, as it does where the event carries the input's own type. Before, those scenarios were refused as ESS-SYNTH-010. Where the conversion may change the value, the ESS-SYNTH-010 refusal now names the conversion, and its help says how to make it one synthesis can follow.

## [0.70.0] — 2026-10-26

### Added

- From `format: ess/32` one command may guard on rows its input names, `when_related: {via: input.<field>, exists: false | predicate: …}`, beside a row-set guard, `when_related: {entity, where, exists | count | forall}`, as an adopter asked (beyond10x/ess#554): "connect two ports that exist and face the right way, unless a wire already leaves the source" is one command. The one precedence rule answers a missing named row first, in declaration order, then every refusal over a present named row or a row set in declaration order, then the accepting branches; the interpreter follows it, synthesis witnesses each branch it can arrange on rows the declared commands create and names the branch it cannot, as `ESS-SYNTH-001` does, and generated Rust and Go keep such a command an obligation, named. Below `ess/32` the pair keeps its `unsupported_construct`, its message unchanged and its hint naming `ess/32`; a `when_subject` guard beside a row set keeps it at every format.
- From `format: ess/32` a struct may declare no fields, `fields: []`, as an adopter asked (beyond10x/ess#649). Open (`undeclared_fields: ignored`), any object is a value and the schemas admit any member; closed, only `{}` is, and TypeScript realizes it as `Record<string, never>`. The generated Rust decoder refuses a value that is no object, as the Go decoder does. Below `ess/32` an empty struct keeps `ESS-TYPE-007`, its message unchanged and its hint naming `ess/32`. An enum or a union with no variants is still refused at every format.
- From `format: ess/32` a lifecycle state may declare its wire spelling, `states: [{name: Indexing, wire: indexing}, Ready]`, as two adopters asked (beyond10x/ess#639). JSON Schema, OpenAPI, AsyncAPI and the generated Rust, Go and TypeScript spell the state `indexing` and refuse `Indexing`; guards, transitions and conformance suites keep the declared name. Two states spelled alike are refused as `conflicting_declaration`. Below `ess/32` the mapping is refused as `unsupported_format_version` naming `ess/32` at the state, where it was a whole-file `invalid type: map`. `ess verify diff` reports a changed spelling as `VariantWireNameChanged` on `<Entity>.State`, and Entity Runtime lowering refuses a spelled state as `StateWireNameUnsupported`. A view ordered by a respelled state keeps its generated query an obligation, as one ordered by a respelled enum does.
- The synthesized Rust server's `wire` module decodes published events, as an adopter asked. `decode_system_event` reads the envelope `encode_system_event` writes, `{"event": …, "payload": {…}}`, back into the system's `SystemEvent`. Each event gets its own `decode_event_<name>`, which reads every payload field under its declared wire name and refuses a payload that is not an object. An envelope naming an event the system does not publish is refused, and the refusal names that event. The web bridge's `wire` module gains the same per-event decoders. Existing functions keep their signatures.
- The synthesized Rust server's surface modules gain `dispatch_with_events` and `handle_with_events`, as an adopter asked. Each answers what `dispatch` and `handle` answer and also returns every typed event published while the call ran, in log order: the command's own events, what its bindings published in turn, and what a held-back delivery retried during the call published. Events already on the system's log when the call started are not the call's and are not returned. A call refused before the command runs returns an empty list. `dispatch`, `handle` and `serve` keep their signatures and answer the same bytes. The Go server has no public dispatch or codecs and is unchanged.
- `ess-conformance` makes the interpreted target's minting and view ordering public, as an adopter asked, in a new module `interpret::values`. `mint(ir, type, tick)` answers the value the interpreter mints for that type on the scenario counter's `tick`-th draw, counting from 1, and `None` for an `Optional` type. `order_view_rows(ir, view, rows)` sorts rows into the order the interpreter answers that view in; rows tied on every `order_by` key keep the caller's order. The interpreter calls these two functions itself, so a renderer or preview that calls them shows the identifiers and row order the interpreter does, without a copy that drifts. Both answer the interpreter's own choice, not a rule of the specification, and may change in a later release.
- `ess generate types` takes `--check`, as the other generating commands do, as an adopter asked (beyond10x/ess#654). With the arguments that wrote a library and its `--out`, it compares the files the command would write with what `--out` holds and writes nothing: it exits 0 when the library is current and 1 with one line per file that is missing, differs, or is recorded in `.ess-output` and no longer generated, each naming `ess generate types`. A copy of the library at another path checks clean, and a file `.ess-output` does not record is not drift. `--check` requires `--out`.
- A view may publish a `Decimal` field, as an adopter asked. The complete subject a wrong-state scenario compares, and a retained command result, now compare a `Decimal` by numeric value, so `1.5` and `1.50` are one value and `1.25` another; before, such a view refused every wrong-state scenario of its entity. A suite that carries one is written as `ess-conformance/58`, or `/59` with declared coverage, and Rust, Go and TypeScript run it; older readers refuse it by version, and every reader refuses a `Decimal` there under a lower major. Go and TypeScript compare the exact value of the number token; the Rust runner reads a non-integer, and an integer past 64 bits, through binary64, so there two decimals that round to one binary64, such as `0.1` and `0.10000000000000001`, compare as one value. A `Binary64` in either observer is still refused, and the refusal now names the field. A suite without such a field keeps its earlier format and bytes.

### Changed

- Under `format: ess/32` two variants of one enum spelled alike on the wire, by name or by `wire:`, are refused as `conflicting_declaration`, because a value there cannot say which variant it is (beyond10x/ess#639). Below `ess/32` such an enum keeps validating.
- The synthesized Rust server's decoders refuse a field that declares a wire name when it is sent under its model name, at that field's path, instead of reading it as absent. This covers command inputs, the types they and event payloads use, and event payloads; before, an optional field sent that way was silently dropped. View parameters are unchanged.
- **Breaking for generated code of a variant that declares `code:`**: a variant's `code:`, `{name: call.started, code: Begun}`, names its identifier in the code `ess generate synthesize` generates for Rust, Web and Go, as a declaration's `naming: {code: …}` does, while the wire value stays `call.started` (beyond10x/ess#662). It validated before and every target ignored it, though the Rust collision refusal named it as the remedy. A model that declares `code:` on a variant sees that variant's generated identifier move to the one it wrote. A written code the target cannot use is refused as `invalid-identifier` where it is written, and the refusal names the code: `Self` on Rust and Web, and on Go any code that is not an exported identifier, such as `begun` or `type`. Go holds a declaration's `naming: {code: …}` to the same rule; before, it emitted such a code verbatim into a module that did not compile.

### Fixed

- A view field written `from: book.cover` is refused as `unsupported_construct` at its line, with the spelling that reads the referenced row as the hint, as an adopter reported against 0.68.0 (beyond10x/ess#675). Where `book` is a reference field of the view's source, or a `references` relation carried by one, the hint is the rewrite, `field: {related: {via: book_id, field: cover}}`; otherwise it names that spelling and `expr:` for a value computed from the source row's own fields. Below `ess/28` the rewrite also names `format: ess/28`. Before, the whole file stopped at ``unknown field `from` `` with no line and no code, and hid every other refusal in it; now they are reported beside it. `from:` is still not admitted, and everywhere else, such as an entity's field, it stays an unknown key that stops the file.
- `ess verify conform synthesize` no longer stops with `error: $suite: InvalidReplay: complete subject snapshot has no comparison;` at `format: ess/26` and later, as two adopters reported against 0.68.0 and 0.69.2. The model had a creating command with a `one_time_response:`, an updating command whose external refusal reads the existing row back, an actor not granted the updater and a `read_your_writes` view of the row. The disclosure cell that sends the updater as that actor kept the read-back and dropped its comparison. It now compares the row after the denied send, as a grant-denied scenario does. Separately, a synthesized scenario that its own suite's admission refuses is no longer written: it is withdrawn and refused as `ESS-SYNTH-001`, and the refusal names the scenario and the step. Before, the whole suite stopped. Suites that were admitted before keep their bytes.
- The synthesized Rust server's decoder of a command input with no fields refuses a value that is no object at `body`, as the field-less event decoder does. Before, `"text"`, `null` and an array were read as the input, and `handle` and the `POST` route ran the command on them; now each is an input refusal, `400` on the route, and nothing is published.
- The accepting branch of a row-set command now gets its scenario when the creator of the rows it selects also refuses the related row on that row's stored fields, for example `when_related: {via: input.parent_id, predicate: tenant != input.tenant}` beside `exists: false`, as an adopter reported against 0.69.2. Synthesis creates the related row so that a refusal reading only its fields passes, writes an optional field a refusal compares with the input where an input then passes every refusal, and sends the creator such an input. Before, the branch was refused as ESS-SYNTH-001, and the refusal named the `exists: false` guard. Where no arrangement passes all such refusals at once, the ESS-SYNTH-001 refusal now names the fewest guards that still refuse, with each predicate printed as YAML that reads back.
- A `Binary64` field in a type that no command, event, error, view, entity, actor, binding or conversion reaches no longer blocks a conformance run, as an adopter reported. `conform synthesize`, `author`, `web` and `run`, and `validate`'s completeness check, admit the model; synthesis writes a note naming each such field, because no scenario sends or reads it. A reached `Binary64` still refuses the model and names its path. `ess synthesize` code generation still refuses every `Binary64` field, reached or not.
- `ess generate synthesize` and `ess verify conform synthesize --http` synthesize an enum variant or a union label whose name is a wire spelling, such as `call.started` or `demo.explanation/2`, as an adopter reported against 0.68.0 (beyond10x/ess#662). The Rust, Web and Go targets derive its identifier as the types generator does, every character other than a letter or a digit a word break: `call.started` is `CallStarted` (`CallEventCallStarted` in Go), and the label stays the value on the wire. Before, every code target refused it as `invalid-identifier`, and the `{name: CallStarted, wire: call.started}` workaround moved the name guards and scenarios use. A label left with no identifier, such as `1.0`, is still refused on Rust and Web, now naming a variant's `code:` as the remedy; Go prefixes the type name, `CallEvent10`. Two labels that derive one identifier, `a.b` beside `a_b`, are a Rust and Web `symbol-collision`. A model whose labels hold only letters, digits, `-` and `_` synthesizes the same bytes.
- The Rust and Web `symbol-collision` of two union labels no longer names `naming: { code: … }` as the remedy, which a union label cannot carry; it says that only renaming one of them separates them. A collision of two enum variants names their flat `{name: …, code: …}`.
- A create-or-update command, an `unknown_instance: true` creator beside updating branches, that also refuses a missing related row through `when_related: {via: input.<field>, exists: false}` now gets a scenario for every branch, as an adopter reported against 0.68.0 (beyond10x/ess#641). Before, synthesis refused the creator as ESS-SYNTH-003 and every other branch of the command as ESS-SYNTH-004. Under the one precedence rule an identity no row carries is answered before the related row is read, so the creator is sent for an unknown identity and a related identity no row carries, and a target that reads the related row first fails it; the refusal is sent for a record the creator stored, naming another missing row. If the intent is to refuse a new record whose related row is missing too, that is a different precedence and this release does not express it. Below `ess/27` the command is still refused as ESS-COMMAND-004.
- `ess generate synthesize` for Go no longer panics on a component reached over the network whose port it refuses, for example because two of its commands derive one Go method name. The component's transport is now refused too, with the port's reason. Before, the Go target failed its own plan check and panicked.

Language: 0 general, 2 one-to-one, 1 part (general share 0%; cumulative 17%).

## [0.69.2] — 2026-10-25

### Fixed

- The outcome scenario of an external branch that copies an `Optional` input through `{input: …, else: …}`, on a command with a `when_related:` guard over the row its input names, sends every run for the row the arrangement created. It ran the branch once more with the `Optional` left out, and that run named a literal identity no step created, so the `exists: false` branch declared before it answered and the scenario failed every target that honours the specification, the model interpreter included. An adopter's render command, whose limiter is reported by an external branch beside a `no-such-patch` refusal, failed `RenderPatch/outcome/rendered-limited` this way under 0.69.1, where 0.68.0 had refused the route; a minimal model fails the same way on every release from 0.50.0. The further runs of such a branch are its siblings', as those of its plain sibling already were, so the scenario keeps its full invocation; an external refusal answered before the row (`before_row: true`) keeps its further runs.

## [0.69.1] — 2026-10-25

### Fixed

- Synthesis finishes in the time 0.68.0 took again where related rows reach their state through a move with a stored-field guard, as an adopter reported. 0.69.0 arranged the rows a creating branch leaves anew for every arrangement that asked, and each level of a chain of related rows asked several times, so an adopter's specification of 9 domains and 125 authored scenarios ran for more than 13 minutes. Those rows are now made once per synthesis and context; the specification synthesizes in 50 s, as on 0.68.0, and keeps the scenarios 0.69.0 added (464 against 0.68.0's 397). The synthesized suites are unchanged.

## [0.69.0] — 2026-10-24

### Added

- From `format: ess/31` a `sets:` entry may store the empty list `[]` in a required `List<…>` field, so a view publishing the field can be filled; generated Rust and Go store an empty list.
- From `format: ess/31` an input of `List` type may carry an `example:`, a list of element values (structs included), which synthesis sends at the plain instance where no guard reads into the list; below `ess/31` it keeps its `type_mismatch`, its hint naming `ess/31`.
- The specify guide has a page for tagged unions (`guides/specify/unions.md`): a `kind: union` declaration with `tag:`, `variants:` and a unit variant that `ess specify validate` accepts, why a union is always tagged, the wire shape of each variant rendered from the JSON Schema `ess generate --kind schema` writes for it, and when to choose a union over a struct of optional fields.
- An `ess-http/1` route binding a command to `delete` may declare `request: {encoding: query}`, as an adopter asked, so a deleting command takes its unmapped input from the query string and reads no body. The OpenAPI projection writes each unmapped field as an `in: query` parameter under its wire name with no `requestBody`, and the generated Rust and Go servers read it from the query string, refusing an unknown key unless the route says `unknown: ignore`. `ess-http/1` and `ess-http-ir/1` stay at their versions; `query` on `post`, `put` or `patch` is still refused as ESS-HTTP-020, which now names `get` and `delete`.
- The views guide says how a view parameter is named on the wire, after an adopter asked: its flat `wire:` names the query parameter in the OpenAPI document and in the generated Rust and Go servers, which refuse the model name as an unknown key, and a view field's flat `wire:` names it in each row. A view field refuses the nested `naming: {wire}` spelling as an unknown field. A test now holds both generated servers to these names.
- An `ess-http/1` outcome may answer one field of the command's response bare, as an adopter asked: `body: response.<field>` writes that field's value alone, a JSON string where the field is a `String`. The field must be declared and not `Optional`, on a `returns: true` outcome without `error`; anything else is ESS-HTTP-024. The OpenAPI document describes the body as the field's schema under `{command}.{outcome}.Response`, and the generated Rust and Go servers write the same bytes.
- An `ess-http/1` command route may carry `errors:`, one answer for every outcome with `error` that `outcomes:` does not list, as an adopter asked, so a binding states an `external:` refusal's status once instead of per outcome and the derived `502` is replaced. It is held to every check a listed outcome is, once per outcome it covers, reported at `routes[i].errors`; on a view or on a route with no unlisted error outcome it is ESS-HTTP-022. A binding using neither form compiles to the bytes it did, and both servers and the OpenAPI document follow `errors` as they follow a listed outcome.
- From `format: ess/31` a `sets:` entry may append to a stored list, as an adopter asked: `{append: input.<field>}` stores the list the subject held before, an absent `Optional<List<…>>` read as empty, with the input element last. Validation refuses an element whose type is not the list's element, a target that is no list and a read outside `input.` as `type_mismatch`, and the source on a creator, in `payload:` or nested as `conflicting_declaration`; below `ess/31` the mapping keeps its meaning and is refused over a list as `unsupported_format_version` naming `ess/31`. The interpreter appends, the synthesized scenario asserts the whole list, generated Rust and Go copy the previous list and push the element, and Entity Runtime refuses it by name. A model without it compiles to the bytes it had.
- `ess generate types` generates a command's input and response and a view's row, as an adopter asked, so HTTP request and response bodies need not be kept by hand. `--root <command>.input`, `--root <command>.response` and `--root <view>.row` select the body the OpenAPI document publishes for that message, built by the same type mapping, and `--all-commands` and `--all-views` select every one, a command's response only where it declares one; they combine with `--all-types` and `--all-events`. A view declaring `shape:` has a row that refers to that type. The Rust, Go and TypeScript libraries decode the bodies the OpenAPI document accepts and refuse the ones it refuses. Under an `ess-http/1` binding the input type still holds the fields a route carries in its path. Any other root was refused as `unknown_root`; type and event roots generate the bytes they did.
- `ess generate types --target rust` adds derives to the generated types, as an adopter asked: `--rust-derive <DERIVE>` adds one of `Eq`, `Hash`, `PartialOrd`, `Ord` and `Default` to every type, and `--rust-derive <type>=<DERIVE>` to that type and the anonymous types it holds. A derive a type cannot satisfy is refused before anything is written as `rust_derive_unsatisfied`, naming the type and the member that blocks it (an `Eq` over a `Binary64` field, a `Default` on an enum); `Ord` without `Eq` and `PartialOrd` beside it, an unknown type or an unknown derive is refused too. The options come from the command line, not the specification, and the types report records them in its configuration.
- `ess generate types --target rust` takes `--rust-fold-null`, as an adopter asked: an optional field decodes an explicit `null` as the missing member, and still omits an absent member when encoding. The report records the option and a `rust_fold_null` obligation at each field it changes.
- `ess generate types --target rust` takes `--rust-drop-unknown-members`, as an adopter asked: an open object with declared fields decodes without keeping the members it does not declare, so its type has no `ess_extra` field. A field-less object is a map and keeps its members. The report records the option and a `rust_drop_unknown_members` obligation at each such object in place of `open_object_storage`. Without any of the three options the generated bytes and the report are the ones they were.
- From `format: ess/31` a field's `presence:` may be `omitted_or_null`: the member may be left out or sent as `null`, both read as one absent value, its schema property is nullable and not required, and a suite admits both spellings; and a view field written field by field carries its source field's `presence:`, so a view's row schema says what the served row sends (beyond10x/ess#677; part of beyond10x/ess#678).

### Changed

- `ess generate types` names a model enum's variants by their declared names, as an adopter reported (beyond10x/ess#658): `variants: [pending, in_review, {name: done, wire: DONE}]` generates the Rust variants `Pending`, `InReview` and `Done`, each renamed to its wire spelling, the Go constants `<Type>Pending`, `<Type>InReview` and `<Type>Done`, and a TypeScript constant named as the type with those three members; they were `V0` to `V2` and the TypeScript type had no members. An enum where one declared name has no identifier in `PascalCase`, or two names have the same one, keeps `V0`, `V1`, … on every target, as it generated before, so no model that generated stops generating. The generated JSON Schema annotates an enum with `x-ess-variants`, each variant whose name differs from its wire spelling; an enum without one keeps its bytes. An enum from a schema bundle declares no names and keeps `V0`, `V1`, ….
- The `Cargo.toml` of the synthesized Rust HTTP server, in the workspace layout's server crate and as the single crate's optional `server` dependencies, takes compatible ranges at the tested minimum (`clap = "^4.6.7"`, `uuid = "^1.26.1"`, `time = "^0.3.45"`), so a consumer workspace that already locks newer patches of these crates keeps them; it pinned each with `=`. The normalization target's manifest keeps its exact pins, because its bytes belong to every existing `ess-normalization/N` format.
- The `Cargo.toml` that `ess generate types` writes for a Rust library takes compatible ranges at the tested minimum (`serde = "^1.0.229"`, `serde_json = "^1.0.151"`, `time = "^0.3.45"`), as an adopter asked, so adding the crate to a workspace that already locks newer patches of these crates no longer downgrades them; it pinned each with `=`. The `exact-numbers` feature stays default-on, so numbers keep their exact handling; a consumer that wants binary64 numbers and no workspace-wide `serde_json/arbitrary_precision` depends on the crate with `default-features = false`.

### Fixed

- A binding scenario whose trigger row's creator guards the target row's stored fields acts on the row the arrangement made selectable; it acted on a second row and failed. A binding writing to the row named in the trigger's input acts on the row the trigger's own guard arranged.
- A refusal-policy scenario for a missing related row is refused as ESS-SYNTH-010, naming the trigger, only when every command publishing the event refuses that missing row itself; it was synthesized and failed. Where one publisher does not, the scenario is set up through that publisher.
- The outcome scenario of a command whose event an unbounded `retry` binding answers names the row that binding needs, so the retry ends; the interpreter answered it unsupported. This covers a per-refusal policy with an unbounded `retry` and a row identity stored on the trigger's subject.
- A binding scenario whose trigger reads the stored fields of the row it names, where that row's state cannot be followed (another binding acts on it during the arrangement), is refused as ESS-SYNTH-010; it was sent naming a fresh row the trigger refused, and failed. A trigger that updates the related row and refuses an unknown one (`unknown_instance:`) counts as refusing the missing row for a refusal-policy scenario, as an `exists: false` branch does.
- An `existing_instance:` outcome beside a `when_related:` list-membership guard (`not: {exists: {in: entries, …, that: entry.action == input.action}}`) gets its scenario; it was refused as ESS-SYNTH-004. The related row is now searched with a list that holds the value the fixed input names, when its creator sets that list from its own input.
- Where no creator sets that list from its own input, the `existing_instance:` scenario is refused as ESS-SYNTH-004, naming the creating branch, the related entity and the `when_related:` branches the send cannot pass over, the list-membership branch among them, with a hint to set the compared fields from the creator's input. It was refused as ESS-SYNTH-003 "no candidate of the 1 tried satisfies `…` stored related row selecting this branch", which named no guard.
- A command reading two related rows through its input names each row once: the row a stored reference is pointed at is created under its own name, and the rows beside are held while the searched row is filed under one of them. Before, the site beside a machine was opened again under the same name, so the machine sat in another site and `elsewhere` scenarios answered `not-alpha` or `tagged`.
- A `when_related:` branch read through a stored reference, on a state the subject's creator refuses, gets a passing scenario: the related row is created, the subject is arranged, and the row is moved to that state afterwards. Before, the row was moved first and the creator refused it, so the setup failed. Where a creator branch creates the row straight into that state, a row another creator leaves in a state the subject's creator accepts is used instead; where no such row exists, the branch is refused by name at synthesis time.
- A command reading a parent row and a child row it owns, both named by its input and joined by a guard such as `box_id != input.box_id`, gets passing scenarios for the branches after that guard: the child is created in the parent the input names. On 0.67.0 and 0.68.0 the child's own parent was opened again under that parent's name, so `elsewhere` answered in `labelled` and `not-a`. A branch reading the child's stored parent in a state the child's creator refuses, such as a `locked` box, now opens the parent, creates the child and then moves the parent; the parent was moved first and the creator answered `locked`. Both were fixed by the two entries above, and a box-and-item fixture now holds the reported shape, with all 17 of its scenarios passing on the interpreted target.
- A moving `affects:` entry gets its scenario when the rows it moves are created by a branch below a `when:` refusal, or below a `when_related:` refusal of a state the related row is not held in; both were refused as ESS-SYNTH-001. Where no row the filter selects can be created at all, the refusal names the creating branch instead of the state the move arrives in, and each set-effect cause prints its own `help:` line instead of the one about finite input types.
- A `when_related:` branch needing the related row in a later state is synthesized when a move on the way there has a guard over the row's stored fields that the plain created row fails. The arrangement also creates the row with inputs chosen toward that guard, and keeps those rows apart in its search. It used to keep only the plain row, refuse with ESS-SYNTH-003 "over the rows 1 bounded arrangements left", and refuse every scenario built on that one (ESS-SYNTH-004). Example: an adopter's create branch guards one list input and copies another list whole, and the move's guard reads both.
- An authored scenario document whose `type:` is not an `ess-scenario/N` format is refused as ESS-AUTHOR-002, naming its format, whatever other keys it carries; it was refused as ESS-AUTHOR-001 for its first key outside the scenario format, such as `story`. A document without `type:` is refused for the missing key rather than for an unknown one. The ESS-AUTHOR-002 help says a repository-defined trace format is not a scenario input and stays out of `--scenarios` and `ess-inputs.yaml`.
- The interpreted target's ESS-CF-TARGET refusal for a broken invariant carries a `help:` line when the invariant reads an `Optional` field the row holds absent and an outcome stores with `{generated: true}` alone, naming every such outcome and `{generated: true, present: true}`; it carried no hint. The specify guide says a minted `Optional` value an invariant requires is declared that way.
- In a view assertion and in the fields of an expected error, a struct member that is absent and one that is `null` are one value at any depth: inside a list element or a nested struct, an asserted `value: null` matches a row that omits `value`, and an asserted element that omits it matches a row carrying `null`. Either spelling failed on one target, because the interpreter omits an `Optional` member left unset and other targets publish `null`. The Rust, Go and TypeScript runners compare alike. A member written with a value still fails against an absent one, and `null` still fails against a value. Without a declared type in the suite, a `Map` key holding `null` also reads as an absent key. Event payloads and observed invocations stay exact.
- A `when_subject:` branch over a field its creator sets to a literal and a field it sets from its input, such as `all: [mode == Key, route == D]` where the creator writes `mode: Key` and `route: input.route`, gets its scenario. It was refused as ESS-SYNTH-003 "over the rows 1 bounded arrangements left" when the creating branch sat behind earlier refusals over Booleans. The creator's literal now decides that half of the guard, including under `not:`, and the creator is sent with the input that sets the other half, changing only the fields of a struct input the guard reads. Where the creator's literal contradicts the guard, the other half still steers the creator, so a later move that writes the literal the branch reads arranges the row. A branch over a literal that no outcome writes is still refused as ESS-SYNTH-003, naming it.
- An awaited system-issued command whose `Optional` input `sets:` copies into the row is compared with that input only when the target issued it. A target that issued the command without it, which the specification allows, errored with ESS-CF-SUITE "the awaited answer carried no `note`". Now an answer that omits the input or spells it `null` counts as leaving it out: the row read back after the await holds the field empty, and an event or expected invocation relaying it must carry it absent or `null`, so a target that publishes or relays a value it never issued fails. An issued input is still compared, and a wrong stored value still fails. The suite bytes are unchanged. The Rust, Go and TypeScript runners read it alike.
- A generated Rust server answers a command whose `Json` field is nested as deep as intake admits (64 levels) with its declared outcome through `handle`; `handle` panicked. The server read its own answer back with the intake reader, and the answer holds the value a few levels deeper than the request did. It now reads its own answers with `json::parse_written`, which keeps its own stack and has no depth limit, so an answer the model nests deeper (a struct holding a list of itself) reads back too. A request one level deeper is still refused 400 at intake with the same body, and `handle` refuses an input `Value` nested deeper or holding a number JSON cannot spell as `Refused::Input`, after the grant check as the route does. An answer that is not JSON, because the realization built a `Json` number JSON does not spell, is now `Refused::Undelivered` for a command and `Refused::Unmet` for a view, not a panic.
- Every reachable refusal of a long first-match chain gets its scenario. Each refusal's witness must miss every guard above it, and the search split once per guard it refuted, so an adopter's chain of 16 conjunctions over enums and Booleans ran for minutes and refused reachable branches as ESS-SYNTH-003 ("no candidate of the 85 tried satisfies …"). The search now decides each atom where it stands, drops a branch no combination of its inputs can satisfy, takes a refuted guard as met once one of its conjuncts is already false, and searches guards over disjoint inputs apart, so a choice in one is never retried under every choice in another. Guards that share one input, such as ten decoy refusals each ending `and k == true` above the target, are still searched apart once the goal decides that input, and otherwise one case per value of it at a time. It stops a goal after 1,024 steps; a refusal it gave up on now says so, naming that bound and how many goals it cut short, also where the refusal is restated as the invariants of the entity the input is copied into or drawn on a stored row. A 16-refusal chain over a 4-valued enum, a 3-valued enum and 6 Booleans now takes 53,983 steps; a 12-refusal chain took about four million before. A refusal no input reaches past the ones above it is still refused by name.
- A `<command>/grant/denied` scenario that reads a `read_your_writes` view after the refused send reads it at the token of the last command that ran before the refusal, and compares the row as the scenario requires. It errored with ESS-CF-SUITE "no consistent view query preceded the snapshot assertion", because the refusal returns no token and the read was skipped. A refusal runs nothing, so it is not a write, and a target that changes the row on a refused send now fails the comparison. A command that ran and returned no token still leaves the read unmade, and the comparison after the refusal now fails naming that command; it errored with the same ESS-CF-SUITE line. The suite bytes are unchanged. The Rust, Go and TypeScript runners read it alike.
- The OpenAPI document of a `query`-encoded `ess-http/1` route, on `get` or `delete`, declares a non-optional `List` input as `required: false`; it declared `required: true`, while both generated servers read an absent key as the empty list and answer the command. The parameter keeps `style: form` and `explode: true`, and other required query parameters are unchanged.
- `ess verify conform author` refuses, as ESS-AUTHOR-041, an act expecting a `when_related:` branch when a branch the precedence order answers before it reads the same related row with a guard the expected one implies, such as two refusals both `when_related: {via: input.locker_id, predicate: accepting == false}`. The refusal names the earlier branch and cites the precedence order. The act was accepted and the interpreted run then failed it, because the first declared answers whatever the row holds. An earlier branch's own `when:` must hold for the act's input, and implication is read from the guards' shape (equal guards, a conjunct, a disjunct) and from comparisons of one field against literals: `free_slots < 1` implies `free_slots < 5`, and on a `Boolean` field that is not `Optional`, `accepting != true` implies `accepting == false`. Text literals are compared only for equality of the same guard, because two spellings may name one instant. An expected guard that does not imply the earlier one is accepted as before.
- `ess verify synthesize` witnesses a `when_related:` refusal whose guard tests an `Optional` input's presence, such as `{any: ["not defined(input.tenant)", tenant != input.tenant]}`. It refused it as ESS-SYNTH-003, because it tried only inputs that send `tenant`. It now also tries an input that leaves the field out, on a related row that holds the field the guard compares, so a target that fills the absent `tenant` from the parent's fails the suite. A boundary that no row and input can meet under three-valued comparison, because the guard compares a value the boundary leaves absent, is no longer searched or refused. Rows that a command's `affects:` changes and only that guarded command creates are arranged under a subject that holds the compared field, and each creating input is checked against the refusal on the row's values. The command's own success scenario names a related row that holds the field, because the interpreter stops as undecidable where the comparison reads a value the row lacks. Before, it was `unsupported`. Suites for models without such a guard are byte-identical.
- The caller-swapped half of a synthesized scenario keeps the struct members no guard reads. A command writing `input.settings.tags` into a field another command's row-set guard reads was sent a whole new `settings` in the swapped half, so its `Optional` `cover` came back absent and `ShelveBook/outcome/shelved` answered `no-cover`. Only the member the guard reads is drawn afresh now, and every other member is sent as the first half sent it. An input a `when_related:` test compares with the row the guard names, such as `version == input.version`, is no longer drawn afresh either: that row is the run's own, so the swapped half sends the stored value the first half sent, and `StartReview/outcome/same-version` passes. Where that stored field is itself written from another command's input that a row-set guard reads, so the swapped half draws it afresh, the tied input is drawn with it and the tie holds. A fresh value that would move the command under test to another branch, because a `when_related:` or stored-subject guard of a branch up to the one under test reads the stored field the value is written into, on the row the command addresses, is refused: the scenario keeps its first run, and a note names the swap left out. Reported against 0.68.0 (beyond10x/ess#672).
- A creating or updating branch that copies an `Optional` input into its row keeps its scenario when a view filtered by the row's identity, such as `agent_id == param.agent_id`, reads the entity. It was withdrawn as ESS-SYNTH-001 "creates a second row under a value a row it created still holds". Each further run of the branch, with one `Optional` left out, created its own second row for that view's `Excludes` check, and every run gave that row the same identity. Each run's second row now takes a name and an identity no earlier run of the scenario used. Reported against 0.68.0 as `CreateAgent/accepted` and `UpdateAgent/updated` disappearing once `MintEmbedToken` and `RevokeEmbedToken` were added. Those two commands were not the cause: the scenarios are dropped without them too (beyond10x/ess#679).
- A compact predicate written `<field> in <list>` or `<field> not in <list>`, such as `action not in input.frontier_actions` in a `when_subject:` guard, is still refused as ESS-SPEC-012, and the refusal now names the quantifier that tests membership: `not: {exists: {in: input.frontier_actions, as: x, that: action == x}}`. The refusal named no form before, though that quantifier already tests whether a stored field is an element of a `List` input, and its negation tests that it is not.
- `ess verify synthesize` witnesses both sides of a `when_subject:` guard that tests whether a stored field is an element of a `List` input, such as `{not: {exists: {in: input.frontier_actions, as: x, that: action == x}}}`. The side where the list holds the stored value was refused as ESS-SYNTH-003, and the other side was sent an empty list. The list that holds the value now also holds another element ahead of it, and the list that does not is non-empty. A target that ignores the list, tests only whether it is empty, or reads only its first element now fails a scenario.
- The accepting branch of a row-set command gets its scenario when the rows it selects by `field == input.<x>` are created by a command that refuses a missing related row with `when_related: {via: input.<x>, exists: false}`. It was refused as ESS-SYNTH-001 "… is not decidedly passed over: its row set is True": the creator's guard pointed each arranged row at a related row of its own, so no row named the value the send carried, and without the guard the scenario was synthesized. The arrangement now creates the related row first, sends the command naming it, and creates every selected row naming it. Where no such related row can be arranged, the ESS-SYNTH-001 refusal names the creating command, its `when_related:` branch and the related entity, with a help line about creating that row; it gave the help about writing the filtered fields from an input, which the creator already did. Branches that were synthesized before keep their bytes (beyond10x/ess#682).
- The ESS-AUTHOR-042 help no longer says the suite checks the presence and type of a minted field dropped from a view row; that holds only for an event's payload and an error's fields. For a view row it names `satisfies: defined(<field>)` on the view and `{$observed: {event: …, field: …}}` (part of beyond10x/ess#680).
- A scenario value written `.nan`, `.inf` or `-.inf` is refused as ESS-AUTHOR-015 naming the number and saying that the type has no non-finite values, because `Decimal` and `Binary64` hold finite values only, as an adopter reported (beyond10x/ess#676). It was refused as "expected Decimal, found null", and at an `Optional` field admitted as absent. The fields-and-invariants guide says that a NaN or an infinity never reaches the domain and that its refusal belongs to the decoder or the binding's `malformed` refusal.

Language: 0 general, 4 one-to-one, 0 part (general share 0%; cumulative 17%).

## [0.68.0] — 2026-10-22

### Added

- From `format: ess/30` drop `exists: false` on a stored reference every writer checks and nothing deletes (#509).
- `ess/30` suites re-read a kept reference's row after each branch writing either entity, so deleting it fails (#509).
- G1 grid O: from `format: ess/30` a selector's `where:` may write `coalesce(field, d) == v` for an absent `Optional` (#627).
- From `format: ess/30` an authored scenario may pin a `{generated: true}` value, which the suite checks exactly (#623).
- G4: from `format: ess/30` an `external:` race narrowed by `when_subject:` may declare `compensates: true` (#623).
- G1 grid R: from `format: ess/30` a view's `filter:` may order a `Timestamp` field against `now`, the instant of the read; generated Rust and Go view queries refuse it by name (#560).
- G2 grid R: from `format: ess/30` the `where:` of `instances:` and of an `affects:` entry may read the row's lifecycle `state` (#564).
- Generated Rust and Go serve a command whose kept stored reference has no `exists: false` branch (#509).
- The model interpreter answers a response field typed by a constrained string newtype; ESS-SYNTH-001 names a response field it cannot witness.

### Changed

- A view whose `source:` is a list is refused as `unsupported_construct` at `view.<name>.source`, naming navigation; it was a parse error (#564).
- The ESS-SYNTH-003 refusal of a plain `external:` race below a held-state branch now names the narrowed race as its fix (#623).

### Fixed

- Synthesis witnesses an `existing_instance:` outcome whose creator sits behind `when_related:` guards; where it cannot, ESS-SYNTH-004 names the guarding branches.
- A generated Go package passes `go vet` from Go language 1.26; regenerate the package (#629).
- A ranked head filtering on a field a later command sets is arranged through that command; specs unchanged (#626).

Language: 0 general, 1 one-to-one, 4 part (general share 0%; cumulative 18%).

## [0.67.0] — 2026-10-21

### Added

- G4: `external:` may carry `when_subject:` to apply only to the rows it selects; set `format: ess/29` to use it (#554).
- G1 grid O: a guard may write `coalesce(x, d) == v` for an absent `Optional`; set `format: ess/29` to use it (#620).

### Changed

- One-time read cells name the reader, in new suites `ess-conformance/56`/`57`; older suites keep their bytes (#614).
- From `format: ess/29` a branch declared below one a later step answers is refused; reorder such branches (#554).
- Entity Runtime's `RelatedGuardUnsupported` refusal says why no bound row copy stands in; specs unchanged (#554).

### Fixed

- A guard's `coalesce(x, d)` reads `d` where `x` is absent, not `Unknown`; specs unchanged, regenerate suites (#620).
- A ranked head scoped by another head's value ranks above the rows its scope placed; specs unchanged (#618).
- A ranked head over owned rows scoped by another head's owner is synthesized under that owner; specs unchanged (#621).
- A connective child ordering two `Integer` inputs (`a <= b`) is witnessed, not refused; specs unchanged (#622).
- An authored scenario isolating a connective's child withdraws that child's `ESS-SYNTH-022`; specs unchanged (#619).
- Synthesizing a command that reads many row-set selectors takes seconds, not hours; specs unchanged (#624).

Language: 0 general, 0 one-to-one, 2 part (general share 0%; cumulative 19%).

## [0.66.0] — 2026-10-20

### Changed

- Under report format 2 the generated Go and TypeScript runners show an unsupported required
  scenario as a skipped subtest or case carrying the target's reason (Go `t.Skipf`, TypeScript
  `t.skip`), where each such subtest used to fail, so a JUnit or test report no longer reads it as a
  failed assertion. The run still fails once: the enclosing test fails with one message naming how
  many required scenarios were unsupported, and the process exits nonzero. The report is unchanged
  (`unsupported`, `execution_status: failed`, `go-scenario-status/2`); a held scenario the target
  cannot hold `now` for still skips without failing the run, and report format 1 is unchanged
  (beyond10x/ess#616). Regenerate a Go or TypeScript package to take it up.

## [0.65.0] — 2026-10-20

### Fixed

- A binding into a set effect that publishes an event once per changed row (`each: changed`) gets
  `flow` and `delivery` scenarios that pass. Before, they waited for the event with no row
  arranged, so the interpreter failed ESS's own suite. Synthesis now creates one row the filter
  selects before the trigger, resting where the event's `when_state:` publishes it. Where it cannot,
  both scenarios are refused with `ESS-SYNTH-010`, naming the set effect (downstream report,
  2026-10-20).
- A binding whose failure policy is selected per refusal gets its
  `<binding>/binding/refusal/<outcome>` scenario for a `when_related: {via: input.<field>, exists:
  false}` refusal. The refusal is no longer refused as one that cannot be forced: the trigger is sent
  naming a row that does not exist, so the invoked command answers the refusal on every attempt.
  This holds where the binding maps that input unconverted from an event field the triggering
  command copies from its own input (downstream report, 2026-10-20).
- A row-set `when_related:` guard is witnessed in a model that declares bindings, as long as no
  binding writes the guarded entity. Any binding used to make every row-set guard unwitnessable.
  Where a binding does write the entity, the refusal's help now says so and points to an authored
  scenario, instead of asking for a creating command to write the filter's fields (downstream
  report, 2026-10-20).
- An `affects:` entry's rows are arranged when their creating command refuses a missing related row
  (`when_related: {via: input.<field>, exists: false}`) and the filter ties that input to the
  outcome's subject: the creation is sent naming the arranged subject, which exists (downstream
  report, 2026-10-20).
- A binding whose target row is named by a stored field of the trigger's row (`{subject: <field>}`
  in the triggering payload) gets its `flow`, `mapping` and `delivery` scenarios. Synthesis arranges
  the target row first, and the trigger's row is created holding its identity. This needs the
  trigger's creating command to write that field from an input, unconverted. Otherwise the
  `ESS-SYNTH-010` refusal names the stored field (downstream report, 2026-10-20).
- A one-time outcome's `command/<command>/<outcome>` disclosure cell reaches its branch the way the
  ordinary suite does: a branch comparing the caller is sent by a second caller over a row the first
  created, an `unknown_instance:` branch for an identity no record carries, and a `wrong_state:`
  branch on a row in a state the command's moves leave out. Before, these cells were refused with
  `ESS-SYNTH-003`, or with `ESS-SYNTH-008` saying the scenarios "drifted apart" (downstream report,
  2026-10-20).
- A `denied/<command>` cell sends the first branch that can be arranged, not the first declared
  (downstream report, 2026-10-20).

## [0.64.0] — 2026-10-20

### Added

- From `format: ess/28` a view reads the row a reference of its source names, one hop, as that
  row is when the view is read (`docs/design/generic-language-features.md` § G2, navigation,
  grid R's view-field and view-filter rows): a field declares `field: {related: {via:
  <reference>, field: <field | state>}}`, typed `Optional` since it is absent where the reference
  is absent or names no row, and a filter reads `<reference>.<field>`, unknown there, so the row
  is not shown. The interpreter reads the referenced row at query time; synthesis files one
  `<view>/reference/<field>` scenario per view and reference (suite `ess-conformance/54`, or `/55`
  with coverage) reading the view before and after the referenced row changes, beside a decoy row
  and an absent reference; the Rust, Go and TypeScript runners give one verdict on it; generated
  Rust and Go keep such a query an obligation, named; `ess verify diff` reports a field's source
  moving as `field-source-changed` (`ess-diff/21`). An aggregate, paged or `absent:` view and an
  order key read through a reference are refused by name; below `ess/28` every such read is
  refused naming `ess/28`, and a model without one keeps its IR and suite bytes
  (beyond10x/ess#564, beyond10x/ess#447).
- From `format: ess/28` a branch requires several related rows at once, `when_related: {all:
  [{via: input.<field>, predicate: …}, …]}`, each row named by its own input identity and
  satisfying its own predicate: two ports both facing inbound refuse a wire in one branch. Validation
  partitions it with the other rows' branches and requires each row's `exists: false` answer; the
  interpreter reads every row; synthesis arranges each listed row to hold its predicate, the others
  beside it so that nothing answers first, and decoys around the first; the Rust, Go and
  TypeScript runners give one verdict on it. Generated Rust and Go keep the command an obligation
  and Entity Runtime lowering refuses it, each by name; below `ess/28` it is refused naming
  `ess/28` (downstream report 2026-10-19, finding 11).
- From `format: ess/28` a value reads the lifecycle state of the row a reference names,
  `{related: {via, field: state}}`, typed as that entity's `State`: a refusal names the state that
  blocked it, and its scenario asserts the state the arranged row holds. Generated Rust and Go keep
  the command an obligation and Entity Runtime lowering refuses it, each by name; below `ess/28`
  it is refused naming `ess/28` (beyond10x/ess#557, downstream report 2026-10-19, finding 9).
- From `format: ess/28` a guard refuses a list of references naming a missing row,
  `when_related: {via: input.<list>, exists: false}` over a `List<…>` of one entity's identity
  (grid R's `when_related:` row, the existential over a list's elements of
  `docs/design/generic-language-features.md` § G2): taken when some element names no row, never
  for an empty list, and the refusal publishes the first such element with `{missing:
  input.<list>}`. The interpreter reads every element; synthesis sends the refusal a created row
  then an unknown identity and asserts the payload names the second, the accepting branch two
  created rows, and every other run of the command an empty list. A `predicate:` over the listed
  rows, a list in `all:`, a stored list and a list beside another related row are refused by
  name; generated Rust and Go keep the command an obligation and Entity Runtime lowering refuses
  it, each by name; below `ess/28` the guard keeps its refusal, its hint naming `ess/28`
  (beyond10x/ess#558).

Language: 0 general, 0 one-to-one, 4 part (general share 0%; cumulative 19%).

## [0.63.0] — 2026-10-19

### Added

- From `format: ess/27` a value may be computed by an expression, `{expr: "<expression>"}`, in
  `sets:`, an event's `payload:` and an error's `payload:`, and a view field may be computed from
  its source row, `{name: elapsed, type: Duration, expr: "ended_at - started_at"}` — the first
  cut of the typed expression language (G1, `docs/design/generic-language-features.md`; grid O's
  arithmetic and time rows, in the value positions of grid R). `+ - * /` over Integer and Decimal
  are exact, `/` is an `Optional<Decimal>` at six places half-even and absent at a zero divisor,
  `round(x, digits, half_even | half_up | down)` rounds a quotient once; `abs`, `min`, `max` and
  `coalesce(a, b)` are functions; `Timestamp - Timestamp` is a `Duration`, `Timestamp ± Duration`
  a `Timestamp`, and `60s`, `5m`, `1h` are literals. An expression reads `input.<path>` and, on an
  existing subject, `subject.<field>`, or a view's source fields, and is typed against the field
  it fills. The interpreter and synthesis compute it with one shared evaluator; synthesis runs the
  branch again on inputs worth checking the figure on — the reads apart, a zero divisor, a rounding
  tie either way. The generated Rust and Go behaviours and queries and Entity Runtime keep such a
  command or view an obligation, named by the expression. Below `ess/27` the shape keeps its
  nested-mapping reading and a refusal of it names `ess/27` (beyond10x/ess#560).
- From `format: ess/27` a value reads what its branch established (G1 narrowing, grid R's subject
  column in the error payload). A refusal guarded by a related row the addressed record's stored
  reference names, `when_related: {via: <field>, …}`, reads that record's stored fields with
  `{subject: …}`, so an error can name the incident a review belongs to. An `Optional` input reads
  at its present type in a `when_related:` branch over it (`via: input.<field>`): an absent
  reference selects no such branch. A stored `Optional` field reads at its present type under its
  own `when_subject: {predicate: defined(<field>)}`, and `{related: {via, field}}` under
  `when_related: {predicate: defined(<field>)}`. Synthesis asserts the named value in the error,
  the stored identity included where the arrangement named it by a literal; the interpreter reads
  the record the reference was followed from. Every other `Optional` read keeps its refusal; below
  `ess/27` these do too, the hint naming `ess/27`. The generated Rust and Go behaviours keep a
  command copying a value its branch narrowed an obligation, named by the read, rather than
  copy the declared `Optional` into the inner type (beyond10x/ess#555, beyond10x/ess#556).
- From `format: ess/27` a command outcome's guard reads a fact through a digest or encoding
  function (grid O's text/bytes family, in the guard positions of grid R): `challenge !=
  base64url(sha256(ascii(input.verifier)))` states RFC 7636 PKCE `S256` as a held-row predicate.
  `sha256` takes a String (its UTF-8 bytes) or Bytes, `base64url` Bytes, `ascii` a String; each
  is pinned by its standard's known answers, the RFC 7636 Appendix B example included, and a
  misuse is refused naming the type the function takes. The same functions are expression values
  under `{expr: …}`. Synthesis issues the stored challenge the verifier it sends computes for the
  accepting branch and sends one computing another for the refusal; a held-state refusal is
  witnessed on a row and input where a refusal declared after it holds too, so the declaration
  order is checked. The interpreter and the Rust, Go and TypeScript runners agree on every
  scenario; the generated behaviours keep such a command an obligation and Entity Runtime refuses
  the guard (`FunctionCallUnsupported`). A function elsewhere is refused by name, and below
  `ess/27` an unquoted call spelling is refused naming `ess/27`; quoted it is the text it spells
  (beyond10x/ess#584).
- From `format: ess/27` an `each:` entry of `affects:` may move or delete the row each element
  names (`moves: <Entity>.<transition>`, `deletes: <Entity>`), and `each:` may carry a `where:`
  over the element and the input, so one call takes each named row to its own transition by the
  answer the input carries for it, one entry per answer. Entries apply in the order written; an
  element naming no row, or one whose row rests outside the move's `from` states, is skipped, and
  nothing is created. Synthesis witnesses each entry on a row of its own, a row the first moving
  entry skips and a decoy no element names; the interpreter applies them; `ess verify diff` names
  the element filter and the move under `outcome-set-effect-changed`. Below `ess/27` the entry
  keeps its refusal, naming `ess/27`; an entry without either keeps its IR bytes
  (beyond10x/ess#596).
- `ess verify conform diff --from <suite> --to <suite>` says what changed between two suites: the
  scenario ids added, removed and changed, grouped by the construct each is about (a command's
  outcomes, an entity's transitions, one field and aspect of a one-time disclosure), with the parts
  of each changed scenario that differ and the steps removed from and added to it. `--format json`
  writes an `ess-suite-diff/1` document a CI comment can carry. Scenarios are compared as read, so
  a newer spelling of the same scenarios is no change (beyond10x/ess#572).
- `ess verify conform synthesize --check` compares the suite, or the `go` or `typescript`
  package, the command would write with what `--out` holds, byte for byte, writing nothing: exit 0
  when current, 1 naming each missing or differing file. The commit guide gains a row for the
  `--target ir` suite: commit it where `ess verify impact --suite` or a review reads the base
  revision, check it with `--check`, review a change with `ess verify conform diff`
  (beyond10x/ess#571).
- Suite `ess-conformance/52` (or `/53` with coverage) states once what a scenario repeated for
  every declared event: the declared event catalog and each marked command's one-time response
  authority are written at the suite root; a run of `expect_no_event` steps, or an
  `expect_not_granted` step's `unpublished` list, is written by the catalog events it leaves out;
  and a one-time trace keeps only its required origins and its longest wait, the scan of every
  catalog event after each operation being the rule. A scenario no longer grows with the number of
  declared events. Rust, the generated Go and TypeScript runtimes and the declaration player
  expand these before admission, so every scenario means and runs as before. A suite carrying a
  one-time trace is now written at 52 or 53; a suite with neither keeps its format and bytes
  (beyond10x/ess#570).
- `ess specify validate --format json` links each refused disclosure scenario to the refusal whose
  cause it repeats: an entry of `completeness.unscenarioed` carries `caused_by`, the scenario id
  of that refusal. Every refused id is still listed and `counts.unscenarioed` is unchanged; the
  key is additive and absent where a refusal is its own cause. Suite bytes do not change
  (downstream report, 2026-10-18).
- A value type's invariants are observed wherever a view publishes a value of the type inside a
  wrapper: the element of a `List`, the value of a `Map`, the present value of an `Optional` or the
  payload of one `Union` variant. The new `value_invariants` view expectation (suite
  `ess-conformance/52`, or `/53` with coverage) carries the declarations the position reaches, and
  the runner checks every actual occurrence against the type's invariants, `alphabet:` and
  `prefix:`, so an empty element, one outside the alphabet, or a bad element after a good one
  fails; an empty list, an absent `Optional` or another variant is legal but no witness, and a row
  must hold at least one value there. Filed as `<type>/invariant-wrapped/at/<view>/<field>/<digest>`.
  The reference runner, the interpreted target and the browser product execute it; the generated
  Go and TypeScript runners admit the suite and report that scenario `unsupported`, naming
  `value_invariants`. A position reached only across a recursive type is refused by name. A suite
  without such a position keeps its format and bytes (downstream report, 2026-10-18).
- Source format `ess/27`: a binding condition and a binding selection may compare a `Boolean`
  leaf with `true` or `false`, `where: [event.direction == inbound, event.bridged == false]` and
  `first: {in: legs, where: item.held == false}`. `condition-false` flips the flag; the
  interpreter, the generated Rust and Go dispatch and selection helpers, and the Go and TypeScript
  conformance runners evaluate it. A text literal against a Boolean leaf stays a type mismatch and a
  bare Boolean path stays refused. Below `ess/27` the comparison is refused as
  `unsupported_format_version` naming `ess/27`, and a Boolean read only by `defined(...)` keeps
  its `{kind: other}` IR leaf and its bytes (downstream report, 2026-10-18).
- Format `ess/27`: a command guarding on a related row (`when_related:`) may declare an
  `unknown_instance:` branch for the row its input addresses. Under the one precedence rule (below)
  it answers at step 2, after the input-guarded refusals and before the held state and every
  related row's `exists: false` and predicate refusal. Synthesis sends the branch an identity no
  row carries beside a present related row that selects the first predicate refusal, and again
  beside a related row no record carries, so a target reading the related row first fails; the
  interpreter and generated Rust and Go answer in that order. Below `ess/27` the pairing stays
  `conflicting_declaration`, its hint now naming `ess/27`; older documents keep their bytes
  (downstream report, 2026-10-18).
- `ess generate --kind schema --schema-id-base <URI>` gives every projected JSON Schema document a
  root `$id`: the base, an absolute URI ending in `/` or `:` without a query or fragment,
  followed by the document's path under `schema/` (`types/<name>.schema.json`, …). The documents
  are then registry resources `ess generate schema validate` accepts as written. The base is the
  adopter's; any other `--kind`, or none, refuses the option, and without it no byte of the
  projection moves (https://github.com/beyond10x/ess/issues/590).
- `ess generate schema validate` and `validate-bundle` read an instance file ending `.yaml` or
  `.yml` as the JSON value its YAML denotes, through the reader ESS sources are read with. A tag,
  a key that is not a string, a number that is not finite, a key written twice or a second
  document is refused, naming the file and pointer. `validate-bundle` now reads JSON numbers as
  `validate` does (https://github.com/beyond10x/ess/issues/591).
- Source format `ess/27`: a `kind: struct` type may name one field as its shorthand,
  `shorthand: <field>`, and a value of the struct may then be written as that field alone: with
  `shorthand: op`, `getIssue` is the value `{op: getIssue}`. The field must be declared, required
  and a scalar on the wire (a primitive other than `Json`, an enum, or a newtype over one), and
  every other field `Optional`; each breach is refused by name at `<type>.shorthand`, the key on
  any other declaration as `unsupported_construct`, and below `ess/27` as
  `unsupported_format_version` naming `ess/27`. The IR names the shorthands beside the types
  (`shorthands`, omitted when empty, so a model without the key keeps its bytes and digest), and
  the JSON Schema, OpenAPI and AsyncAPI definition of such a struct is `oneOf` the field's schema
  and the struct's object, closed unless it declares `undeclared_fields: ignored`, annotated
  `x-ess-shorthand` with the field's wire name
  (https://github.com/beyond10x/ess/issues/594). The generated Rust, Go and TypeScript model
  types read the short form beside the object; a numeric shorthand field is refused for Rust.
  `ess verify diff` writes `ess-diff/20` for a struct whose `shorthand:` was declared
  (`expanded`), dropped or moved (`narrowed`), as
  `type/<name>/shorthand-changed`. Synthesis of a Rust or Go server or the web app refuses such a
  struct by name, since their codecs decode it from its object only, and conformance withdraws
  each scenario that would observe one, refusing it with the type.
- Format `ess/27` reads one precedence rule for which guard answers first
  (`docs/design/generic-language-features.md` § G4): a branch answers in the order of what it must
  read — the request alone (input-guarded refusals, `external:` marked `before_row: true`), then
  the addressed record's existence, then its held state, then the rows around it (every
  `exists: false`, then every related row's and row set's refusal), then the accepting and external
  branches — and within one step the first declared whose condition holds. Under it a missing row
  the input names answers after the addressed record's existence and held state rather than first,
  `existing_instance:` on a command reading a related row answers with existence, and a
  `when_related:` refusal answers before every accepting branch on every command. The precedence
  plan, the interpreter, synthesis and the generated Rust and Go behaviour read it; synthesis sends
  a missing related row beside each earlier step's question, so a target reading the row first
  fails. Entity Runtime still refuses `when_related:` by name. Below `ess/27` every command keeps its
  order and answers (beyond10x/ess#554).
- Format `ess/27` admits every guard pair `conflicting_declaration` refused for want of an order,
  and the one precedence rule answers it: `when_related:` beside `when_subject:`,
  `when_subject_state:`, `when_state_changes:`, `input_absent:`, `wrong_state:` in any composition
  and an `external:` marked `before_row: true`; `when_subject:` beside `when_subject_state:`;
  `wrong_state:` beside explicit subject-state guards; two refusals over one related row, the first
  declared answering. The interpreter answers the addressed record's existence at step 2 whatever a
  later step selects, synthesis arranges a held-state branch beside a related guard by the held
  state alone, and generated Rust and Go read the addressed row at step 2. Below `ess/27` each pair
  keeps its refusal, the hint naming `ess/27` (beyond10x/ess#554, beyond10x/ess#282).
- Format `ess/27`: a creating `unknown_instance:` branch may pair with a branch that only preserves
  the record its input names ("ensure the record exists"), the creation answering an identity no
  record carries and the preserving branch every stored one; synthesis witnesses both, and the
  interpreter and generated Rust and Go answer them. A `deletes:` sibling stays refused. Below
  `ess/27` the pairing keeps its `conflicting_declaration`, the hint naming `ess/27`
  (beyond10x/ess#535).
- `ess/27`, a new specification format. A model below it keeps its meaning,
  its IR bytes and its compiled digest; each construct below is refused under an earlier header as
  `unsupported_format_version` naming `ess/27`, or keeps the reading it had there
  (`ess specify formats` prints the row).
- A minted value may be required present, `{generated: true, present: true}` in an `Optional`
  field: the implementation must supply a value, and the interpreted target and synthesis treat it
  as present. A `sets:` entry may store the value its own outcome publishes,
  `{payload: <Event>.<field>}`, so the stored row and the event carry one minted value; synthesis
  requires the minted row value from the view that shows it. Below `ess/27` both shapes keep their
  nested-mapping reading (beyond10x/ess#545,
  `docs/design/minted-value-sources.md`).
- A command the system issues itself: an actor may declare `system: true`, and a command every grant
  of which is such an actor is system-issued, with an optional `await_within: PT<seconds>S`.
  Conformance awaits its outcome rather than invoking it: synthesis writes `await_outcome` and
  `expect_not_issued` steps and `{kind: awaited}` values, authored acts may await it, and the
  interpreter, the Rust runner and the generated Go (`AwaitTarget`) and TypeScript (`awaitOutcome`)
  runtimes answer them. A suite carrying them is `ess-conformance/52` (ordinary) or `/53`
  (coverage), cumulative over every major below; older readers refuse both by version. A binding
  invoking a system-issued command is refused. `ess verify diff` reports an actor becoming or
  ceasing to be the system as `actor/<name>/system-changed` and a moved bound as
  `command/<name>/await-within-changed`, `ess-diff/20` vocabulary: the first is `breaking` for
  callers, the reverse and every bound move `compatible`
  (beyond10x/ess#542, `docs/design/system-issued-commands.md`).
- A value may read the head of an ordered selection, `{related: {entity, where, order_by, first}}`:
  the first row the selector selects by `order_by`, the identity the last key, struct identities
  included, with ties declared unordered where the model says so. It compiles to its own IR arm,
  the interpreter publishes it, and synthesis witnesses it with several selected rows in order and
  with commands reading several selectors (beyond10x/ess#543,
  `docs/design/ordered-related-head.md`).
- A set effect's `instances:` or `affects:` filter may read the candidate row's identity, as a
  row-set selector reads it, so an `affects:` entry can pin the one row its subject names
  (`where: call_id == subject.call_id` over the call). Synthesis witnesses the pin, and the
  generated Rust and Go servers execute such an entry; every code target now owes a set effect as
  an obligation instead of refusing the workspace (beyond10x/ess#547,
  `docs/design/set-effect-identity-filters.md`).
- A selector's `where:` may read a value its own outcome publishes, `payload.<Event>.<field>`, so
  one selector scopes another's rows, the IR row selection listing the published values it reads.
  The interpreter resolves them in dependency order and refuses values that read each other, and
  synthesis arranges nested heads with cross decoys in the other outer rows
  (beyond10x/ess#549, `docs/design/published-value-operand.md`).
- A selector may test each candidate's related rows: `exists: {in: {entity: <E>}, as: <b>, that:
  <P>}` walks every row of `E`, `<b>.<field>` reading the row and a bare name still the candidate,
  so a command picks the best slot among those whose two sides each hold a `Present` membership and
  refuses by name when none does. It stands in the `where:` of a related read or a head and of a
  row-set `when_related:`, tied to the candidate by a conjunct `<b>.<field> == <candidate field>`;
  `forall` over rows, nesting, an untied test and a binder shadowing the candidate are refused, and
  every other predicate site refuses it by name. The interpreter and the history checker evaluate
  it over the same snapshot as the candidates, and synthesis arranges the related rows of each
  selected candidate and, per test, a higher-ranked candidate that fails it, so a target ignoring
  the test, testing one side or dropping a conjunct or the tie fails a scenario. `Quantified::over`
  in `ess-primitives` is now a `Collection`, and `FactSource` gains a defaulted `rows`
  (beyond10x/ess#551, `docs/design/related-rows-quantifier.md`).

### Changed

- `now` in a view filter stays refused, and the refusal now names the idiom that keeps the bound
  in the specification: `from`/`to` view parameters the caller sends, `<field> >= param.from` and
  `<field> < param.to`. A view read has no clock a suite fixes, so no scenario could check the
  rows either side of a `now` bound (beyond10x/ess#567).

### Fixed

- `ess generate schema import-document` imports what `ess generate --kind schema` writes: a
  struct's `x-ess-shorthand` is retained as the other `x-ess-*` annotations are, and a document's
  root `$id`, written by `--schema-id-base`, is read as its identity and changes nothing the bundle
  validates. An `$id` below the root, or one that is not a string, is still refused.
- `shorthand:` on a command is refused at `<command>.shorthand` as `unsupported_construct`, as on
  every other declaration that is not a type, rather than stopping the file as an unknown field.
- `ess verify conform diff` admits both suites as every other verb does: a document admission
  refuses, such as one carrying a key no suite format defines, is refused by name rather than
  diffed with the key dropped.
- A suite's `absent_events: null` or `unpublished_events: null` is refused, as the generated Go
  and TypeScript runtimes refuse it, instead of being read as left out. The generated Go runtime
  refuses a wrapped value-invariant scenario below suite/52, as the TypeScript runtime does.
- Synthesis help: a `when_related:` row set whose rows no arrangement gives the branch is told
  what the filter needs written, not to drop an input; the help of a recursive or overflowing
  value-invariant position no longer says an authored scenario checks the invariant (one can
  expect the row's exact value there); and a view field that expands past the edge bound is
  refused only for the value types it reaches. A model field whose name starts like a lifted
  caller input no longer drops the scenario that names it.
- The Entity Runtime refusal of an ordered head, `{related: {entity, where, order_by, first}}`,
  names that form, and `ess_domain::binding::validate_bindings` reads the format its type registry
  records rather than the newest one. `ess verify conform synthesize --help` names the route for a
  Rust implementation under `--target`.
- `ess specify validate` refuses a branch whose literal writes break an invariant of the entity
  they land in, as a literal breaking a newtype's invariant already was: `sets: {capacity: 0}`
  beside `invariants: [capacity > 0]`, in a subject's `sets:`, a set subject's or an `affects:`
  entry's, is `conflicting_declaration` naming the branch, the literal and the invariant. Only an
  invariant every field of which the branch writes with a literal is decided, with the `state` the
  branch arrives in where it reads one; a value read from the input stays the run's to decide
  (downstream report, 2026-10-19).
- A `when_related` refusal of `via: subject.<field>`, or any other path that names no input
  field, gives a hint naming both accepted forms from `ess/22`, `via: input.<field>` and the bare
  stored field `via: <field>` (`via: node_id` for `subject.node_id`); through `ess/21` the hint is
  unchanged (downstream report, 2026-10-19).
- `ess verify diff` reports a domain's display name or summary edit, on a domain both revisions
  declare, as `domain/<name>/display-name-changed` or `domain/<name>/summary-changed`, compatible
  for callers, readers and history, in `ess-diff/20`. It was `system/<name>/unclassified-changed`,
  `unknown`, so a summary edit failed `--fail-on breaking-or-unknown`. A domain's wire name stays
  unclassified, and `ess verify impact` still owes everything for either (downstream report,
  2026-10-19).
- Synthesis witnesses a set effect, an `affects:` entry or a `when_related:` row set whose filter
  reads a field the arranging command writes from its caller (`sets: {owner: {caller: user_id}}`):
  each arranging act is sent as a caller whose attribute carries the value its record needs, so
  records sit on both sides of the filter. Such a branch was refused with `ESS-SYNTH-001` (`no three
  rows the filter selects`). A served command witnessed this way also gets its
  `<command>/grant/denied` scenario. A suite that did not refuse such a branch keeps its bytes
  (downstream report, 2026-10-18).
- A filter reading a stored field no declared command writes is refused naming the field
  (`` `<entity>.<field>` is `<type>`, which a filter reads and no declared command writes ``), with a
  help line saying to declare a `sets:` for it. A filter whose records the arranging commands cannot
  produce no longer gets the help line about the command's input; it says to write each field the
  filter reads from an input or a caller attribute. The `ESS-SYNTH-001` repair in the diagnostics
  reference says the same (downstream report, 2026-10-18).
- `ess verify conform synthesize` prints one block per refusal cause, not one per one-time
  disclosure cell. A cell refused for the same cause as an ordinary outcome scenario it sends or
  arranges through, such as an update of an entity no command creates, is counted under that
  outcome's refusal (`and 3 disclosure scenario(s) that send <command>, refused for the same
  cause`). Cells of one marked field and aspect refused for one reason of their own, such as the
  `read/<view>` cells of every actor not granted the origin, are counted under the first of them.
  The summary line adds `N distinct cause(s)` when the two numbers differ. A disclosure cell's
  own refusal now reads `the disclosure cell cannot be arranged or observed: <reason>`, in place
  of a `no witness` line about an inventory type and a hint about input field types
  (downstream report, 2026-10-18).
- A value or entity invariant reading a text's `.count`, such as `value.count >= 1` on a `String`
  newtype a view publishes directly, is asserted on the view row (suite `ess-conformance/40`, or
  `/41` with coverage) instead of being refused with ESS-SYNTH-013 or ESS-SYNTH-011 as "a `.count`,
  which a view row does not assert in this suite format". A list's `.count` is still refused, named
  as such (downstream report, 2026-10-18).
- ESS-SYNTH-011 no longer says a list field is "published by no view of the entity" when a view
  publishes it and the invariant reads it through `forall` or `exists`: it names the list as
  published and read element by element, which a view row does not assert, and its help points to
  declaring the rule on the element's type. The ESS-SYNTH-013 help names only remedies that answer
  the case: publishing the type somewhere a view reads it, or an outcome that leaves a row there with
  the field set from what the command sends (downstream report, 2026-10-18).
- A binding whose invoked command chooses its branch by a `when_related` guard over the row an
  input names (`exists: false`, a predicate over the row's stored fields, the default) gets its
  `flow`, `mapping` and `delivery` scenarios instead of the `ESS-SYNTH-010` refusal "whose branch
  is decided by an input the event fills". Where the binding maps that input unconverted from an
  event field the trigger copies from its own input, synthesis creates the row through its
  creating command so the accepting branch is taken, and sends the trigger naming it. A guard that
  also reads the invoked command's input, or a row named by an identity the implementation mints,
  keeps the refusal. A model without such a binding keeps its suite bytes
  (downstream report, 2026-10-18).
- A binding condition over an event member the trigger fills from the row an input names,
  `{related: {via: input.<field>, field: <field>}}`, gets its `flow`, `mapping`, `delivery` and
  `condition-false` scenarios instead of `ESS-SYNTH-010` "fills `event.<member>` from neither an
  input nor a literal". Synthesis creates the row through its creating command with a value the
  condition holds for, or fails for, and sends the trigger naming it; an enum leaf works under every
  format with binding conditions, a Boolean leaf from `ess/27` (downstream report, 2026-10-18).
- A binding's `on-failure` scenario, and a `drop` or delivery-context one, forces only an
  `external:` branch that refuses. It forced the first `external:` branch even where that branch
  accepts, and then required a consequence the honest system never publishes; such a binding is now
  refused with the reason that no branch can be forced to fail (downstream report, 2026-10-18).
- Synthesis arranges the rows of a row-set guard over a field a creating branch copies from another
  row with `{related: {via: input.<field>, field: …}}`: that row is arranged first, holding the value
  the selected row or a decoy needs, and the creating command is sent its identity. Both branches of
  such a guard were refused as `ESS-SYNTH-001` ("its own row set is Unknown"); suites of models
  without such a copy keep their bytes (downstream report, 2026-10-18).
- A bare `<binder>.utf8_bytes` under a quantifier over a list written `input.<list>` in a command
  guard is the UTF-8 byte length, as `{utf8_bytes: <binder>}` is: `exists: {in: input.tags, as: s,
  that: "s.utf8_bytes != s.count"}` compiles to the same predicate as the structured form instead of
  being refused as `ESS-COMMAND-002` (downstream report, 2026-10-18).
- `ess generate schema import-document` and `import-bundle` accept the `x-ess-*` annotations
  `ess generate --kind schema` writes, retaining them as written and asserting none, so a
  projected document imports and `validate-bundle` checks instances against it. An `x-ess-*`
  keyword the projector does not write, such as `x-ess-binary64` or `x-ess-source`, is refused like
  any other unknown keyword, so an import cannot mint a codec or an import record. A document
  without `x-ess-*` keywords imports to the same bundle bytes (https://github.com/beyond10x/ess/issues/593).
- A `String` newtype's `alphabet:` is asserted by its projected JSON Schema, OpenAPI and AsyncAPI
  definition as an anchored `pattern` beside `x-ess-alphabet`, so `ess generate schema validate`
  refuses a value outside the alphabet as the generated Rust decoder does. The class is sorted, a
  run of three or more characters is a range, and every character other than an ASCII letter or
  digit is a four-digit `\u` escape: `0123456789abcdef` projects to `^[0-9a-f]*$`. With a
  `prefix:` the two are one pattern, `^0x[0-9a-fx]*$`; a length invariant stays an annotation.
  An alphabet holding a character outside the Basic Multilingual Plane keeps the annotation only
  (and its prefix's `^<prefix>`), since no class reads it alike with and without the `u` flag.
  `ess generate types` reports the alphabet once, as `model_alphabet`, and no separate `pattern`
  obligation for it. Projections of models without an alphabet keep their bytes; adopters'
  `--check` reports drift once for each alphabet newtype
  (https://github.com/beyond10x/ess/issues/592).
- `ess verify conform author` refuses an act that claims an exact value for a field the model
  leaves to the implementation, as `ESS-AUTHOR-042` naming the field, the value and the branch
  that mints it. Such an act was accepted, and its suite then passed only where the
  implementation happened to mint that value. It covers an event's payload and an error's fields
  where every branch that can publish them marks the field `{generated: true}` (or
  `{generated: true, present: true}`, or `{input: f, else: {generated: true}}` where the act sends
  no `f`, or a struct leaf marked so), and a view row's stored field where every branch the
  scenario reaches writes it so, including through `{payload: <Event>.<field>}`, and no `setup:`
  states it. A reference (`{$observed: …}`, `{$instance: …}`) is still accepted, and so is the
  field left out, whose presence and type the suite still checks. The Rust, Go, TypeScript and
  browser coverage readers admit the new code (beyond10x/ess#544,
  `docs/design/authored-generated-values.md`).
- Synthesis sends an `Optional` input absent unless the command reads it, or a branch copies the
  value it is stored as onward (`{related: …}`, a selected row's field, `subject.<field>`), and
  present in the branch scenario that copies it, instead of filling every optional input
  (beyond10x/ess#546).
- A minted ordered head refuses only its own branch, naming it, instead of every sibling branch of
  the command (beyond10x/ess#552).

Language: 1 general, 7 one-to-one, 7 part (general share 7%; cumulative 20%).

## [0.62.0] — 2026-10-16

### Added

- The generated Rust decoder of a newtype enforces what the newtype declares: its alphabet, its
  prefix and its invariants. A value that breaks one is refused with the path and the constraint
  (`broken_constraint` on the type), so a served route no longer admits it
  (beyond10x/ess#579, decoder half). A constraint the emitter cannot check refuses the target by
  name.
- A suite can fix the instant a target reads as `now` for one command: the `hold_now` step
  (`{step: hold_now, seconds: <n>}`, suite `ess-conformance/50`, or `/51` with coverage) stands
  before the `execute_command` it holds and names a `now_offset`, so a value sent as a `now_offset`
  can sit exactly on a `now` boundary. The runner holds its command clock at that instant, or asks
  the target through the new optional `ConformanceTarget::hold_now` (the generated Go runtime's
  `NowHolder`, the TypeScript runtime's `holdNow`); a target without it reports the scenario
  `unsupported`, naming `hold_now`. A suite without the step keeps its format and
  bytes (https://github.com/beyond10x/ess/issues/586).
- Synthesis adds one scenario on each `now` boundary a command decides by — an input guard, or a
  `when_subject:`/`when_related:` predicate over a stored field written from an input — with the
  value sent exactly on the boundary and a `hold_now 0` before the command under test, filed as
  `<command>/outcome/<outcome>/held/<field>/<seconds>`. A value is not moved onto a boundary across
  another `now` boundary on the same field, so every other comparison, and every row set a
  decision counts, stays as it was. The `guard-boundary` mutant (`<` to `<=`)
  answers apart there, so a target that holds `now` kills it; the interpreted target of
  `ess verify conform mutate` is given no clock and reports it `inconclusive`, not `survived`.
  A model with such a guard therefore gets a suite in
  `ess-conformance/50` (`/51` with coverage); its off-boundary scenarios keep their bytes, and a
  target without `hold_now` reports only the new scenario `unsupported`, named and counted; unlike
  any other unsupported scenario it does not fail the run, so a target that passed before keeps
  its verdict and exit status in the Rust, Go and TypeScript runners
  (https://github.com/beyond10x/ess/issues/586).
- The Rust spec-types crate a model realizes enforces a String newtype's alphabet and the text
  length its `value.count` invariants bound. Such a type is still serialized as its plain string,
  but its decoder refuses a value outside the alphabet or the length, naming the type's schema
  pointer and the broken constraint (`broken_constraint` on the type). The types report no longer
  lists `model_alphabet` as an obligation for it (beyond10x/ess#579, spec-types half). A newtype
  that declares neither keeps its exact generated bytes.
- The generated Go and TypeScript sequential explorers (`Explore`) draw a `Timestamp` input, as
  the concurrent ones already did, and decide a guard over `now` against a clock,
  `ExploreOptions.Now` (TypeScript `now`), the wall clock by default. Where a guard compares a
  `Timestamp` with `now`, a drawn instant lies an hour to a day either side of an instant it
  compares with, so a target reading its own clock decides the step as the model does, and a step
  whose answer would still turn on when the target reads its clock is reported in `Undetermined`
  rather than sent. Before, every command with a `Timestamp` input was excluded
  (https://github.com/beyond10x/ess/issues/582).
- The sequential explorers perform an outcome that `deletes:` its supplied subject: the row leaves
  the model, every view must lose it, and a later step may name the deleted identity, which the
  model answers as an unknown instance, so a single-use resource is explored through its
  redemption. Concurrent exploration still leaves such a command out and now says why: its
  workload is drawn before any call runs, so a later call can name the deleted row
  (https://github.com/beyond10x/ess/issues/583).
- Runtime format `ess-runtime/2`, compiled to `ess-runtime-ir/2`, beside `/1`. A workload may
  declare `schedule:` (a cron expression, an optional IANA `time_zone`, `overlap:` forbid, replace
  or allow, history limits, `suspended`, start and run deadlines, a retry limit and a restart
  policy), and `ess generate project helm` renders it as a `batch/v1` `CronJob` whose job template
  carries the pod a Deployment would, with a `PersistentVolumeClaim` per named volume that every
  run mounts. A scheduled workload without `run_deadline_seconds` is refused as unbounded; an
  invalid cron expression, an unknown time zone, `replicas`, legacy `storage`, a provided endpoint
  or a readiness probe beside a schedule, a deadline below one and a negative retry limit are
  refused naming the workload. Every workload kind also takes pod settings: container `resources`
  (cpu and memory requests and limits) and `read_only_root_filesystem`, workload `security`
  (`run_as_user`, `run_as_group`, `fs_group`, `run_as_non_root`) and `service_account_token`, a
  secret slot `mount:` rendered as a read-only `secret` volume with `items` and an octal `mode`,
  and a process `image` given as a reference pinned by digest, rendered verbatim. An
  `ess-runtime/1` document keeps its compiled bytes, digest and chart, and refuses the new keys
  naming `ess-runtime/2` (`docs/design/runtime-workload-kinds.md`).
- `ess-runtime/2` containers take TCP probes (`readiness_tcp_port`, `liveness_tcp_port`, rendered as
  `tcpSocket`), and workloads take pod `annotations` and `affinity` (`node_labels` as required node
  affinity, `spread_across` as pod anti-affinity against the workload's own pods, preferred unless
  `spread: required`). An `ess-runtime/2` document is refused, naming the field, where the chart
  would not install or not say what the document says: a day of week of 7, an `int32` count or a
  pod security id above 2147483647, a container, workload, volume or mounted secret slot whose pod
  name is not a DNS-1123 label, a secret item key Kubernetes refuses or an item path starting with
  `..`, a request above its limit, and `{{` in any string the chart renders as written, which Helm
  would evaluate at install time. `ess-runtime/1` documents compile as before.

### Fixed

- No generated document carries a `$serde_json::private::Number` map any more. In a build where
  another crate turns on `serde_json`'s `arbitrary_precision`, an `Integer` enum attribute was
  published in `x-ess-attributes` as `{"$serde_json::private::Number": "2"}` instead of `2`, in the
  `OpenAPI` and `AsyncAPI` documents and the `/openapi.json` a generated server serves. Every YAML
  write now writes such a number as the number, as a build without the feature does, and a corpus
  test pins every projection of every example to the bytes of a build without it
  (https://github.com/beyond10x/ess/issues/579).
- Format `ess/26`: an external refusal (`external:` or `external_when:`) beside an existing-row
  branch reads the addressed row back and requires it unchanged, so a witness of the refusal can
  no longer pass while the command deletes or rewrites the row (#587). Models below `ess/26`
  keep their suite bytes.
- The caller-swapped half of a synthesized scenario draws fresh values for every input a
  `when_related:` guard, a row-set selector or its `forall:` test reads, and for every input
  written into a field such a selector reads, whatever its type (#580). A key unique across
  callers, such as a `name` refused when any row already holds it, no longer makes a correct model
  fail its own suite on `--target interpreted`. Suites of models without such guards keep their
  bytes.
- Synthesis arranges a guarded stored value or a related row's state through the declared command
  that reaches it: a `when_subject: defined(field)` branch whose field only a later `updates:`
  writes, a `when_related` branch over an owned row moved to the state it reads, and a row-set
  guard over the subject's owned rows in a moved state now get scenarios instead of
  `ESS-SYNTH-003`/`ESS-SYNTH-001`. A field written by another command's `affects:` is not yet
  arranged (https://github.com/beyond10x/ess/issues/553).
- `ess verify conform mutate` scores a mutant whose synthesized suite asks what the baseline's
  asks (the same scenarios and steps, digests aside) as `unwitnessed` (`ESS-MUTATE-004`, "the
  suite does not change") rather than `survived` or `inconclusive`, so a survivor always has a
  suite that differs and still passes. One is a `precedence-swap` of two refusals with the same
  error whose payloads no scenario tells apart.
  Such a report is `ess-mutation-report/7`, with `unchanged_suite` on the mutant; every other
  report keeps its version and bytes (https://github.com/beyond10x/ess/issues/586).

### Changed

- `ess-deployment`: `Process::image` is a `ProcessImage`, `Workload::replicas` an `Option<u32>`,
  and `SecretSlot::environment` and `SecretSlot::key` are `Option<String>`, for `ess-runtime/2`;
  `ContainerRole` gains `readiness_tcp_port` and `liveness_tcp_port`, and `Workload` gains
  `annotations` and `affinity` (`Affinity`, `Spread`).

## [0.61.0] — 2026-10-15

### Added

- `ess generate types --target rust` and `ess generate schema types-bundle` take a repeatable
  `--rust-raw-json <type>` or `<type>.<field>`: the named `Json` values are realized as
  `EssRawJson`, a `Box<serde_json::value::RawValue>` with text equality, so their bytes round-trip
  with or without `exact-numbers`. A location naming no selected type or field, or no `Json` value,
  is refused by name; other targets refuse the flag. Without it the output is unchanged
  (https://github.com/beyond10x/ess/issues/577).
- The one-time response guide lists the disclosure cells synthesis adds for each
  `one_time_response` field, the scenario id shape, how the count grows with actors, outcomes,
  commands and views, and worked counts for three minimal models
  (https://github.com/beyond10x/ess/issues/573).

- History format `ess-history/3`: an operation may record `input` (the command's input as sent),
  `events` (each event a returned answer published, in order, with its payload) and `arranged`
  (the `external:` branches its client arranged before sending it). `ess verify conform
  check-history` steps such an operation with exactly that input, admits only a branch publishing
  exactly those events, holds each payload field the branch maps from the input or a literal to
  the value the model computes, and admits an external answer only where an arrangement of it
  preceded the call's return. So on a model without entities a target answering a declared but
  wrong outcome, publishing a wrong payload or answering an external branch nobody arranged no
  longer passes. A number in `input` or a payload has one spelling (`100`, never `100.0`) and an
  object there repeats no key; either is refused by name. The generated Go and TypeScript
  concurrent explorers record all three on every call. A writer selects the lowest format its
  operations need, so a history without them keeps format 1 or 2 and its bytes; format 1 and 2
  documents still read, and each new field in them is refused by name
  (https://github.com/beyond10x/ess/issues/576).

### Fixed

- Concurrent exploration (`ExploreConcurrent`) arranges an `external:` cause through
  `ConfigureExternalOutcome` wherever the sequential walk would, and a seed reported failing by a
  multi-seed run replays alone, with `ExploreOptions.Seed`, the command sequence it drew inside
  that run (https://github.com/beyond10x/ess/issues/576).
- Synthesis arranges views bounded by period parameters. An aggregate range whose bounds sit on
  two fields (`started_at < param.to, ended_at > param.from`) is arranged as periods at, across and
  inside both edges, each edge row refuted by its own bound. A row-level view whose `Timestamp`
  parameter a top-level ordering compares with a stored `Timestamp` field is sent the stored
  instant's admitting edge and read once more just past it, expecting the row absent. A view whose
  filter a scenario cannot decide no longer drops that scenario: ESS-SYNTH-005 names the read it
  skips (https://github.com/beyond10x/ess/issues/569).
- The retry disclosure cell of a create whose identity the caller supplies sends the origin's
  invocation again and expects the declared `existing_instance:` refusal; without one it is refused
  naming the identity input and the missing declaration, instead of "no established surviving
  subject" (https://github.com/beyond10x/ess/issues/574).
- rustls 0.23.46, for RUSTSEC-2026-0346 to -0349.

### Changed

- CI: each test shard gets three 30-minute attempts per nextest archive download, the last one
  failing the job, so a slow artifact download no longer fails shards whose tests pass.

## [0.60.0] — 2026-10-14

### Added

- Source format `ess/25`. Its first construct: a create-or-update command selects among its update
  branches with `when_subject:` predicates over the stored row's fields and held state, beside an
  `unknown_instance:` branch that `creates:` the row, as `when_subject_state:` already allowed. The
  creating branch answers an identity no row carries before any predicate reads a row, and the
  predicates must partition the stored rows alone (a text field compared in them still needs a
  default branch, as on any command). Synthesis writes the creation on an identity nothing stores
  and one scenario per stored-row branch on an arranged row; the interpreted target and the
  generated Rust and Go behaviour pass them, and Entity Runtime lowering refuses the command by
  name (`ExistenceSelectionUnsupported`). Below `ess/25` the pairing keeps its
  `conflicting_declaration` refusal, now with a hint naming `ess/25`; a model that does not use it
  keeps its IR bytes and digest (https://github.com/beyond10x/ess/issues/530,
  `docs/design/cross-record-and-stored-field-guards.md`).
- From `ess/25`, a command guard compares a text fact with its surrounding ASCII whitespace
  removed: `trimmed:` wraps one of `equals`, `in`, `equals_ignore_case`, `in_ignore_case`,
  `starts_with`, `ends_with` and `contains`, so `not: {reason: {trimmed: {in_ignore_case: [NEW,
  HOLD, DONE]}}}` no longer claims that ` DONE ` is refused when the implementation trims before
  it checks. Only space, tab, LF, VT, FF and CR are removed, at either end, so Rust, Go and
  TypeScript answer alike and a Unicode space compares as itself. It is admitted in `when:`,
  `when_subject:` and `when_related:` and refused elsewhere as `unsupported_construct`, and below
  `ess/25` by format alone, naming `ess/25`. A literal that holds for no text once the fact is
  trimmed is refused as `empty_declaration`, as an empty `in` is: an `equals` or `in` literal,
  case-folded or not, with ASCII whitespace at either end, a `starts_with` literal with it at its
  start and an `ends_with` literal with it at its end; `contains` is not affected. Synthesis sends
  the guarded branch the literal padded with ASCII whitespace, and the other side the literal with
  an inner space and between two U+00A0, also inside a `forall` or `exists` body, so a target
  that does not trim, or trims Unicode spaces, fails a scenario. Entity Runtime lowering
  refuses it as `TrimmedTextUnsupported`, `infra-spec/1` and every suite admission refuse it by
  name, and no suite format changes (https://github.com/beyond10x/ess/issues/532,
  `docs/design/value-expressions.md` § E10).
- `ess/25`: an outcome with `instances:` may publish an event once per row it changed, listed in
  `emits:` as `{event: <name>, each: changed, when_state: <states>}`; its payload reads that row as
  it was before the outcome with `{changed: <field>}` and `{changed: state}`, and `when_state:`
  publishes it only for rows that held one of those states. The interpreter publishes one occurrence
  per admitted row, in ascending order of identity; synthesis claims each with the row's values,
  and a segment of rows the filter leaves out claims none. Entity Runtime and the Rust, Go, Web and
  Clap synthesizers keep refusing set effects by name, the generated explorers leave such an outcome
  out, and `outcome-set-effect-changed` names each per-row event and its filter. Below `ess/25`, or
  on an outcome without `instances:`, the entry is refused at its place in `emits:`; a model that
  does not use it keeps its IR bytes and digest (https://github.com/beyond10x/ess/issues/531,
  `docs/design/set-effects-over-filtered-instances.md`).
- `before_row: true` on an `external:` refusal (`ess/25`): the refusal answers at step 2 of the
  precedence order, among the input-guarded refusals in declaration order, before existence and
  the held state, for a check the implementation makes before it reads the row (a credential, a
  client authenticated before the token it names is looked up). The held-state branches declared
  after it validate, where the `conflicting_declaration` of beyond10x/ess#486 refused them; without
  the key that refusal is unchanged. The key is refused (`conflicting_declaration`) on a branch
  that is not `external:`, on one naming no `error:`, beside `compensates: true`, where the error
  payload reads a row, declared after a branch a later step answers, and on a command declaring a
  `when_related:` branch; below `ess/25` it is refused naming `ess/25`. Synthesis forces the
  refusal on a row the held state would also select and once more on an identity no row carries,
  beside `existing_instance:` on an identity a row already carries, and on an input each input
  refusal declared after it selects; the interpreted target, the generated Rust and Go behaviour and the Go and TypeScript explorers
  answer it there, and Entity Runtime lowering refuses it by name (`OutcomeShapeUnsupported`).
  `ess verify diff` reports the key gained or lost as `outcome-condition-changed`. A model without
  the key keeps its IR bytes and digest (https://github.com/beyond10x/ess/issues/534,
  `docs/design/cross-record-and-stored-field-guards.md`).
- `absent: {row: {<field>: <literal>…}}` on a view (`ess/25`): a view whose filter is the one
  comparison `<identity> == param.<name>` declares its answer for an identity no row carries, one
  default row holding the requested identity, each literal of `row:` (typed as a `sets:` literal
  is, inside the alphabets and invariants of its newtypes) and nothing in the `Optional` fields it
  leaves out. Refused as `conflicting_declaration` on any other filter, on an `Optional` identity
  parameter, beside an aggregate or `paging:`, and on the identity field in `row:`; as
  `missing_declaration` where a required projected field has no value; as `undeclared_reference`
  for a field the view does not project; and below `ess/25` as `unsupported_format_version` naming
  `ess/25`. An `error:` answer is not in this cut. The IR carries `absent: {param, row}` on the
  view, each `Integer` or `Decimal` literal held by value (`1.50` as `1.5`), omitted where absent,
  so other models keep their IR, suites and artifacts. The interpreted target answers the default
  row; synthesis reads the view for an identity no scenario stores beside each stored-row read and
  requires `contains` the identity, every literal and `null` in each `Optional` field `row:` leaves
  out, with no suite format change. Generated view queries stay owed, naming `absent:`; OpenAPI
  states the default row in the read's description. `ess verify diff` writes `ess-diff/19` for
  `view/<name>/absent-changed`, breaking for readers. The `ess-http/1` binding is unchanged:
  `single` still requires `empty`, which a read of an unknown identity no longer reaches on such a
  view (https://github.com/beyond10x/ess/issues/533, `docs/design/read-api-view-idioms.md`).
- An `ess-http/1` route declares how a command's request is encoded:
  `request: {encoding: json | form | query, unknown: refuse | ignore}`. `form` is an
  `application/x-www-form-urlencoded` body, and `query` carries every input field the path does
  not map in the query string, so a command on `get` no longer has to map its whole input to the
  path (`ESS-HTTP-014` admits a query-encoded field). `ess specify http validate` and `compile`
  read the key and write it into the route of `ess-http-ir/1`, omitting `encoding: json`,
  `unknown: refuse` and a `request` holding only those. `ESS-HTTP-020` refuses an encoding outside
  the set, `json` or `form` written on a `get` command, `query` on any other method, an `unknown`
  outside the set, `ignore` beside `json`, and `request` on a view; `ESS-HTTP-021` refuses a
  `form` or `query` field whose type has no flat spelling (a struct, a union, a map, `Json`, or an
  `Optional` or `List` of anything but a scalar), naming the field and its type. A refining
  document restates each refined route's `request` (`ESS-HTTP-012`). A binding that uses no
  `request` compiles to the bytes 0.60.0 wrote, and the format stays `ess-http/1`. The OpenAPI
  projection reads it (below); the generated servers do not yet
  (https://github.com/beyond10x/ess/issues/493, `docs/design/http-presentation-binding.md`,
  "Request encoding").
- An `ess-http/1` route declares the status and body of each outcome:
  `outcomes: {<outcome>: {status, body}}`, the body `envelope` (the default), `response` (the
  command's response, bare, for a `returns: true` outcome without an error), `none` or
  `{<member>: error}` (the error's wire name under `<member>`, beside the error's fields). A view
  route declares `body: single` with `empty: {status}` to answer its one row, and top-level
  `refusals:` overrides the standard `malformed`, `not_granted` and `unfinished` answers with a
  status and a literal body or none. `ess specify http compile` writes them into `ess-http-ir/1`,
  omitting `envelope`, `rows` and an empty `outcomes` or `refusals`, so a binding without them keeps
  the bytes 0.60.0 wrote. `ESS-HTTP-022` refuses an outcome the command does not declare and
  `outcomes` on a view; `-023` a status outside `100..=599`, a `1xx`, a `2xx` on an outcome with an
  error, a `4xx` or `5xx` on one without, and a `3xx` other than `301`, `302`, `303`, `307` and
  `308`; `-024` a body the outcome or route does not admit (`response` without `returns: true`, the
  error object without an error or under a member one of the error's fields travels as, a body on
  `204`, `single` on a command or a paged view); `-025` two outcomes on one status their bodies
  cannot tell apart, an unlisted outcome counted at its derived status with the envelope; `-029` a
  refusal key outside the set, a status outside its class or a body other than a literal or none;
  `-030` `single` without `empty`, `empty` without `single` or an `empty` status outside `4xx`;
  `-031` `single` on a view whose filter does not select its source entity by identity. A refining
  document restates each refined route's answers and `refusals:` (`ESS-HTTP-012`). The status ESS
  derives per outcome moved from `ess_gen::http` into `ess_http::status`, re-exported unchanged, so
  a binding is checked against the same answer the document and the servers write. The OpenAPI
  projection reads them (below); the generated servers do not yet
  (https://github.com/beyond10x/ess/issues/493, `docs/design/http-presentation-binding.md`,
  "Response body per outcome", "Status per outcome", "Standard refusals").
- Composition format `ess-composition/4` adds `roles:`. An entry says that the component one
  imported service selects plays the component another selects (`service:` and `plays:`, both
  service keys of the composition), and which local command stands where in that contract:
  `commands: [{local, stands, contract}]`, where `stands` is `implements` (the local command answers
  the contract command: every contract input field is a local input field of a conforming type,
  compared as type conformance compares fields, and a local input the contract does not declare is
  `Optional` and not `null_when_absent`) or `gates` (the local command decides before the contract
  command succeeds; recorded, not executed, and no inputs are compared). `ess specify compose`
  admits each command on its component's `accepts` surface and writes the roles, in document order,
  into the compiled composition, each end with the system, version, digest and component it was
  checked at. New refusals: `unknown_role_service` (`roles[i].service` or `roles[i].plays` is not
  imported), `conflicting_role` (a role playing its own service, a repeated role or command entry)
  and `role_input_drift` (an `implements` entry whose inputs differ, naming every field); a command
  outside its selected component or undeclared keeps `reference_outside_component` or
  `unresolved_semantic_reference`, its detail naming `roles[i].commands[j].local` or `.contract`.
  `/1` to `/3` documents keep their compiled bytes, and one carrying `roles`, even empty, is still
  refused as an unknown field; the client plan does not change. Delivering a local event through
  the contract's delivery is not part of it (https://github.com/beyond10x/ess/issues/525,
  `docs/design/composition-contract-roles.md`).

- `ess verify conform mutate` scores a `precedence-swap` of two branches `equivalent`
  (`ESS-MUTATE-005`) when every input both branches select is already taken by branches answered
  before both, instead of `survived`: the two then never answer the same request, so their order
  decides nothing. Only branches selected by an input guard alone are subtracted, decided as a dead
  guard is; a branch the held state or a related row also decides is not, and a swap whose overlap
  is partly uncovered keeps the verdict its run gives. Only two branches addressing the same
  stored row through the same input field, or neither a stored row, are scored so: on a row-set
  command their order otherwise decides which row a request neither of them takes reads. The
  entry names those branches in a new `overlap_taken_by` list, apart from `unsatisfiable_guard`,
  which still says only that the two guards never overlap, and its text line ends
  ``— ESS-MUTATE-005: every input both branches select is taken first by `done-paused-default` ``.
  A report or manifest carrying it is the new
  `ess-mutation-report/6` or `ess-mutation-manifest/6`, and one carrying none keeps its earlier
  version and bytes; an earlier manifest carrying it, `/5` included, or one carrying it on a mutant
  that is not a `precedence-swap`, is refused (https://github.com/beyond10x/ess/issues/539).

- An `ess-http/1` outcome declares response headers and a redirect, and a standard refusal
  declares headers. `headers: {<Name>: …}` maps an RFC 9110 token to `{literal: <text>}`,
  `{source: <path>}` (`input.<field>`, `response.<field>`, `error.<field>` or `error.wire`, a
  scalar or an `Optional` scalar) or `{challenge: {scheme, params}}`, one `WWW-Authenticate`
  challenge whose params are literals or sources, so a `401` answers `Bearer` with
  `error: {source: error.wire}` (RFC 6750 §3). `redirect: {location, mode: query | fragment,
  parameters}` sends the caller to the URI a `String` source holds, with each parameter a scalar
  source. `ess specify http compile` writes both into `ess-http-ir/1`, header, param and parameter
  maps in name order whatever the authored order, each name as authored, and omits an empty map,
  so a binding without them keeps its bytes. `ESS-HTTP-026` refuses a header name that is not a
  token, `Connection`, `Content-Type`, `Content-Encoding`, `Content-Length`, `Transfer-Encoding`
  and `Location` in any case, a name declared twice ignoring case, a literal that is not a field
  value, a header reading `error.wire` whose wire name, known when the binding compiles, is not
  one, a source naming no field, a non-scalar or one the outcome cannot supply, `error.wire`
  beside an error field named `wire`, and any source in a refusal's header; `-027` a challenge
  scheme or param name that is not a token, a param twice, a literal param or one reading
  `error.wire` whose text a quoted string cannot carry, a challenge under any other header, and a
  `401` outcome or refusal without a `WWW-Authenticate` challenge; `-028` a `redirect` on a status
  other than `301`, `302`, `303`, `307` and `308`, one of those without a `redirect`, a
  `location` that is not a `String` or a newtype of one, is `Optional` or reads `error.wire`, a
  `mode` absent or outside the set, a parameter name outside RFC 3986 `unreserved`, and a
  parameter twice or reading what a header could not. `-024` refuses a body other than `none`
  beside a redirect. Two redirects on one status, both `body: none`, are told apart when one
  always writes a parameter (its source not `Optional`) the other never writes, so an OAuth
  authorization endpoint answers success (`code`) and error (`error`) both with `302` (RFC 6749
  §4.1.2, §4.1.2.1), and when both write one parameter from `error.wire` and their error wire
  names differ, so `access_denied` and `invalid_scope` both answer `302` with their own `error`
  (§4.1.2.1); `ESS-HTTP-025` refuses two that neither tells apart. A refining document restates
  each refined outcome's headers and redirect and each refusal's headers (`ESS-HTTP-012`).
  The OpenAPI projection reads them (below); the generated servers do not yet (https://github.com/beyond10x/ess/issues/493,
  `docs/design/http-presentation-binding.md`, "Response headers", "Redirects").
- `ess generate --kind openapi --http` projects a binding's stage-2 keys. A `form` route's request
  body is `application/x-www-form-urlencoded`; a `query` route has no request body and no
  `{command}.Input`, and each input field its path does not carry is an `in: query` parameter
  under its wire name, a `List` with `style: form` and `explode: true`. Each declared status is
  its own response: `body: response` answers the command's `{command}.Result` bare, `{<member>:
  error}` an object whose `<member>` is a `const` of the error's wire name beside the error's own
  fields, `none` no content; two error objects on one status are told apart by a discriminator on
  `<member>`. Declared headers are response `headers` (a literal a `const`, a source a `string`
  required unless it may be absent, a challenge a `string` described param by param), and a
  redirect answers a required `Location` header of `format: uri` and no content. A `single` view
  answers its row schema at `200` and no content at its `empty` status, and a `refusals:`
  override replaces the standard answer on every bound operation that can give it. Every response
  of a command whose route uses a stage-2 key, or of a binding that overrides a refusal, carries
  `x-ess-outcomes`, the outcomes it answers in declaration order, because a bare body names no
  branch. `security` and `securitySchemes` stay omitted. A binding without a stage-2 key keeps
  every byte the projection wrote before (https://github.com/beyond10x/ess/issues/493,
  `docs/design/http-presentation-binding.md`, "What OpenAPI writes (k4)").
- `ess generate synthesize --target rust --http FILE [--refines FILE]` emits a Rust server that
  serves an `ess-http/1` binding. A bound route is a template: several methods share one path, a
  path variable is percent-decoded into its input field or view parameter, a path no route matches
  is `404` and one a route matches under another method is `405` naming every method there. A
  `form` request (`Content-Type: application/x-www-form-urlencoded`) and a `query` request are
  decoded by wire name, `+` as a space, a `List` repeating its key; a scalar key given twice, an
  empty non-`String` value, an unknown key under `unknown: refuse`, and a body or query naming a
  field the path carries are malformed. A listed outcome answers its declared status and body
  (`response`, `{<member>: error}`, `none`), its headers, its `WWW-Authenticate` challenge, each
  param a quoted string whose `"` and `\` are escaped, and its redirect, whose parameters are
  form-encoded in name order onto the location's query or as its fragment, an absent optional
  left out; an outcome not listed keeps the envelope at its derived status. A sourced header,
  param or location that cannot be written (a control character, a location that is not an
  absolute URI without a fragment) is never written: the answer is `unfinished` with `committed`
  `true`. `refusals:` overrides `malformed`, `not_granted` and `unfinished` on the routes the
  binding names; every derived route keeps today's answers, and a `single` view answers its row
  bare or its `empty` status without a body. The served `/openapi.json` is the bound document. A
  binding with an open route, or a route a request for `/openapi.json` or `/docs` would match
  (`/{page}` included), is refused at synthesis naming the operation, and `--http` with any target
  but `rust` and `go` is refused by name with exit status 2. Without `--http` every synthesized
  byte is unchanged (https://github.com/beyond10x/ess/issues/493,
  `docs/design/http-presentation-binding.md`, "What the servers write (k5, k6)").
- `ess generate synthesize --target go --http FILE [--refines FILE]` emits a Go server that serves
  an `ess-http/1` binding as the Rust server does: template dispatch over the escaped path, `form`
  and `query` decoding, each listed outcome's status, body, headers, challenge and redirect, the
  `refusals:` overrides, a `405` naming its methods in `Allow`, and a `204` written without a
  length or a body. Where the binding writes the answer, the two servers answer one request with
  the same status, headers and body bytes: a `single` row, a `response` body and an error object
  write their members in the order the model declares them and escape text as the Rust server
  does (U+2028 and U+2029 written as themselves), a `json` body is read as the Rust server reads
  one (text after the document, a lone surrogate escape or nesting past 64 is `malformed`, and of
  a repeated member the first is kept), routes match the path as the request spells it
  (`/openapi%2Ejson` is not `/openapi.json`, and a `404` names the escaped path), and any text a
  binding declares, such as a refusal literal holding a no-break space, is written into the Go
  source as a valid Go string. The same bindings are refused at synthesis, `--http`
  is now refused only for `web` and `clap`, and without `--http` every synthesized Go byte is
  unchanged (https://github.com/beyond10x/ess/issues/493,
  `docs/design/http-presentation-binding.md`, "What the servers write (k5, k6)").

- `ess-http/1`, a document beside the specification that binds its commands and views to HTTP
  routes, pinned to the specification's source digest as `ess-transport/1` is: each route names
  one command or view, a method, and optionally a path template and the input field or view
  parameter each path variable reads. A route without a path is open, for a protocol that leaves
  the path to each server. `ess specify http validate --path MODEL --binding FILE` checks one
  against the specification, and `ess specify http compile … --out FILE` writes its canonical
  `ess-http-ir/1`, routes ordered by path, then method. Every refusal is reported at once with a
  code and the path of the key: `ESS-HTTP-001` another `type`, `-002` a `specification` key that
  disagrees, `-004` a route naming no operation, both a command and a view, or one the
  specification does not declare, `-005` one operation routed twice, `-006` a method outside
  `get`, `put`, `post`, `delete`, `options`, `head`, `patch`, `trace` or not admitted for the
  operation (a view on `get` only; a command on `post`, `put`, `patch`, `delete` or `get`), `-013`
  a command no component accepts or a view no `reached_by: network` component serves, and `-014`
  a command on `get` with an input field the path does not map. Every object refuses an unknown
  key by name, so a key of a later stage of the format (`request`, `outcomes`, `headers`,
  `redirect`) is refused, not ignored. Path templates, parameter sources, route collisions,
  `refines:` and the OpenAPI projection are the entries below
  (https://github.com/beyond10x/ess/issues/493, `docs/design/http-presentation-binding.md`).
- `ess-http/1` path templates, parameters and route collisions are checked. A path starts with
  `/`, has no empty, `.` or `..` segment, no `?`, `#` or `%`, literal segments of RFC 3986 path
  text, and variables only as whole segments `{name}`; `ESS-HTTP-007` refuses each segment that
  breaks this, naming it. `ESS-HTTP-008` refuses a path variable not mapped, mapped twice, or a
  mapping for no variable of the path, and one source read by two variables of a route, at the
  second; `ESS-HTTP-009` a source outside `input.<field>` (command)
  or `param.<name>` (view), naming no field, or of a type a segment cannot carry (anything but
  `String`, `Integer`, an enum, or an unconstrained newtype of one of them). A command on `get`
  now counts an input field as mapped only when a variable of its path maps it (`ESS-HTTP-014`).
  Each component's surface, declared routes together with the routes ESS derives for every
  operation the binding does not name, is checked for two operations on one method and template
  whatever the variables are called (`ESS-HTTP-010`, "two operations claim the same method and
  path") and for a literal beside a variable where one request path matches both
  (`ESS-HTTP-011`; neither takes precedence), each naming both operations; a route refused for
  anything else still replaces its operation's derived route, and is checked whenever its method
  is admitted and its path parsed. In `ess-http-ir/1` parameters are typed sources, and
  `derived_routes` records the derived routes the binding was checked against, ordered by
  component, path, method and operation. IR that breaks what compiling guarantees without the
  specification does not read back, naming the key: `routes`, `derived_routes` or `parameters`
  out of canonical order, an operation routed twice, a derived route for a routed operation, a
  derived path with a variable or outside the grammar, or parameters that disagree with their
  path (https://github.com/beyond10x/ess/issues/493).
- `ess-http/1` refinement: a server binding names the protocol binding it fills in with
  `refines: sha256:<hex>`, the digest of that file's bytes, and `ess specify http validate` and
  `compile` take the file with `--refines FILE`. `ESS-HTTP-003` refuses, at `refines`, a value
  that is no such digest, `refines:` without `--refines`, a refined file whose bytes have another
  digest (reformatting it is a deliberate re-pin), a refined binding that itself refines, and
  `--refines` for a document without `refines:`. `ESS-HTTP-012` refuses a route that changes a
  method or a path the refined binding fixed, or leaves a fixed path open, naming `routes[i]`,
  the refined value and the new one, and a refinement that drops a route of the refined binding.
  Filling in an open path and routing an operation the refined binding does not name are
  admitted. The refined binding is checked against the same specification, its refusals keyed
  under `refined.` (`refined.routes[0].method`). `ess-http-ir/1` records the digest as `refines`,
  absent when the binding refines nothing, so existing IR keeps its bytes, and a reader refuses a
  `refines` that is not a `sha256:` digest of 64 lower-case hex digits
  (https://github.com/beyond10x/ess/issues/493).
- `ess generate --kind openapi --http FILE [--refines FILE]` projects an `ess-http/1` binding:
  the binding is compiled as `ess specify http compile` compiles it, with the same refusals, and
  each operation it routes is served at the declared method and path, so one path may carry
  `get`, `put`, `post`, `delete` and `patch`. Each path variable is a required `in: path`
  parameter with the input field's or view parameter's schema; a command's field carried in the
  path leaves the request body (`{command}.Input` is the body, and is absent with no body when
  the path carries every field), and a view's parameter carried in the path leaves the query. A
  bound operation carries `x-ess-route-source: binding`, as a bound channel carries
  `x-ess-address-source: transport`. An operation the binding does not name keeps its derived
  route and bytes, and every projection generated without `--http` keeps its bytes. A binding
  with an open route is refused, naming each such operation, and writes nothing; `--http` with
  any `--kind` but `openapi` is refused by name, as `--transport` is without `--kind asyncapi`,
  and `--refines` requires `--http`. `ess_gen::http::bound_routes` is the route table with a
  binding (`ess_gen::http::Binding`), `ess_gen::http::Method` gains `Delete`, `Patch` and `Put`,
  and `ess_gen::http::routes` is unchanged
  (https://github.com/beyond10x/ess/issues/493).

- `ess verify conform mutate` mutates the predicate of a `when_subject:` guard and of a
  `when_related:` guard: `guard-negate`, `guard-connective` and `guard-boundary` (strictness swap,
  outward literal and equality flip) edit it as they edit a `when:`, and each mutant is compiled,
  synthesized and scored like the `when:` ones. Its id names the key after the outcome, such as
  `guard-negate/<command>/<outcome>/when_subject` or
  `guard-boundary/<command>/<outcome>/when_related/0`. A model had no mutant on either predicate,
  so a target that ignored such a guard went unnoticed by the audit
  (https://github.com/beyond10x/ess/issues/515). A `when:` mutant keeps its id, and a model with
  neither guard keeps its report and manifest byte for byte; the report and manifest formats are
  unchanged. The `{field, equals}` form of `when_subject:` and a row set's `where` and `forall`
  are not mutated.
- `ess verify conform mutate` says why of every `sets:` entry that has no `sets-drop` mutant.
  Where `sets-drop` is selected, `--target` and `--emit` print, after their own output and on
  stderr in every format, one `note: sets-drop/<command>/<outcome>/<field> has no mutant
  (<reason>): …` per such entry, the reason one of `creates_row`, `source_not_input` and
  `optional_field`. A model whose every write is on a creating branch got no `sets-drop` mutant and
  no word about why (https://github.com/beyond10x/ess/issues/515); the entries are left out as
  before, because there a dropped write only leaves the value to the implementation, and are now
  listed. Which entries have a site is unchanged, and so are the report and manifest bytes and
  formats: the list is not persisted.
- `ess verify conform mutate --scenarios DIR --target interpreted` runs authored `ess-scenario/1`
  scenarios in the audit. `DIR` is read and refused as `ess verify conform run --scenarios` reads
  it. Each scenario runs against the interpreter of the specification as part of the baseline, and
  against the interpreter of each mutant beside that mutant's synthesized suite. One that fails
  against a mutant's interpreter kills the mutant and is listed among its killers
  (`<domain>/authored/<scenario>`). The interpreters run on the scenario clock `run --target
  interpreted` uses, so a `now` guard is decided at the step's instant and a scenario `run` passes
  executes here too. One the baseline fails refuses the audit with `ESS-MUTATE-001`, and one the
  baseline executed that requires an outcome makes that outcome witnessed. One the baseline did not
  execute witnesses nothing and leaves a mutant nothing killed `inconclusive` (or `unwitnessed`),
  never `survived`. A `precedence-swap` whose branches answer alike stays `equivalent`: an authored
  scenario that fails against it differs only in the outcome's name. A mutant only an authored
  scenario pins, such as one on an outcome whose scenario synthesis refuses, was unwitnessed or
  survived because `mutate` ran no authored scenario (https://github.com/beyond10x/ess/issues/515).
  The scenario-clock runner is public as `ess_conformance::now_offset::scenario_clock_runner`.
  `--scenarios` is refused with `--target billing` and `--target oracle-fixture`, which implement no
  mutant, and with `--emit`, `--collect` and `--known-failing`. Without `--scenarios` every report
  and manifest keeps its bytes; no persisted field is added and no format moves. The library entry
  point is `ess_conformance::mutate::audit_with_authored`.

### Changed

- A read-only command can declare `unknown_instance:`. A command whose branches only preserve the
  row its input names (`preserves:` with `instance:` from input), or refuse it through
  `when_subject:`, declares its answer for an identity no row carries, where validation refused the
  marker with `unreachable_branch`. Synthesis writes the scenario that sends such a command an
  identity nothing stores and expects the declared branch and its error; the interpreted target
  and the generated Rust and Go behaviour pass it. A command with no input-addressed branch keeps
  `unreachable_branch`, a creating `unknown_instance:` beside a `preserves:` branch alone is still
  refused `conflicting_declaration`, and a preserving command without the marker synthesizes the
  scenarios it did (https://github.com/beyond10x/ess/issues/535,
  `docs/design/typed-literals-and-unknown-instances.md` section 2b).
- A literal written through a newtype is refused as `type_mismatch` where it lies outside that
  newtype's `alphabet:` or makes one of its `invariants:` other than true, in `sets:`, `payload:`,
  a binding's `mapping:`, an enum variant's `attributes:` and a view's default row alike, with the
  sentence an input's `example:` gets for the same value. Before, only the representation was
  checked, so `code: xyz` over a newtype drawn from `ab`, or `level: 0` over one whose invariant is
  `value >= 1`, validated and named a value no target could hold. A model whose literals are
  values of their types is unaffected (https://github.com/beyond10x/ess/issues/533).

### Fixed

- The disclosure scenarios synthesized for a `one_time_response:` outcome send every command as
  the suite's caller, as the outcome's own scenario does, wherever a command of the model reads
  its caller (`{caller: <attribute>}`). Before, they sent no caller, so an outcome recording who
  issued its secret (`sets: {issued_by: {caller: user_id}}`) left the interpreted target with no
  value to record, and every such scenario came back `unsupported` instead of testing the
  non-disclosure rule. A model none of whose commands reads its caller keeps its suite bytes
  (https://github.com/beyond10x/ess/issues/550).
- The generated explorers (Go `Explore` and the TypeScript `explore`) draw a command with a
  `preserves:` outcome on a supplied subject, instead of leaving the whole command out of every
  sequence. The model leaves the row as it was, state and fields, so a target that changes it on
  the accepted no-op answer (pause when already paused, logout when logged out) fails at the view
  that shows the change, naming the step. Concurrent exploration still leaves such a command out
  with the reason it gave before, and a `deletes:` outcome stays excluded as before
  (https://github.com/beyond10x/ess/issues/536).
- The generated explorers' model applies a selected-rows effect (`moves:` or `updates:` with
  `instances: {where: …}`) to every row the filter selects, as synthesis and the interpreter do:
  a `moves:` takes each selected row resting in the transition's `from` states and skips the
  others, and the outcome's `sets:` apply to every changed row. Before, the model kept the
  selected rows as they were, so the first view read after such a step reported a disagreement a
  correct target did not make. As in the interpreter, a row outside a `moves:`'s `from` states is
  skipped before its filter is read, and an `Optional` field no outcome wrote is read as absent,
  so the row is not selected; a filter reading a field whose value the model does not hold (a
  required field no outcome wrote) is reported in `undetermined` and the draw redrawn. A bulk
  `deletes:` with `instances:` is now excluded by name, as a single `deletes:` is, and so is an
  outcome with an `affects:` entry, which the model does not apply: such a command was drawn
  before and a correct target failed with a view disagreement on the rows `affects:` wrote. The
  sequential explorer also draws a `Decimal` input as it
  draws an `Integer` one, instead of excluding the command ("is a `decimal`")
  (https://github.com/beyond10x/ess/issues/538).
- The generated sequential explorers stop sending a command the target answers `ErrUnsupported`
  (TypeScript: throws `unsupported`) only in the held state of the row that step addressed (a step
  that addresses no row is the state `(no row)`), and keep drawing it in every other state, instead
  of excluding the command for the rest of the run. A target that could not drive a command in one
  state lost the command and every state reachable only through it. A command refused in every
  state it was drawn in, and driven in none, is in `excluded` with the reason it had before, so
  `allowExcluded` and the coverage check read as they did. A command driven elsewhere is reported in
  a new, additive result field `refused` (Go `Refused []Refusal`), one `{command, state, reason,
  count}` per refused state, absent when empty so a result without one keeps its bytes; an outcome
  no step took that a refused step would have taken is in `excludedOutcomes`. The strict assertion
  (`assertExplored` without `allowExcluded`) fails on a nonempty `refused`, as it failed on the
  exclusion each refusal made before, and `allowExcluded` accepts it; the message lists each refusal
  on its own line (command, held state, reason, steps not sent) under its own heading, never among
  the exclusions, and marks an excluded outcome only a refused step would have taken. A view the
  target refuses stays excluded for the run, and concurrent exploration keeps its per-command
  exclusion. A seed now names a different sequence wherever a command was refused, because the
  command stays in the draw
  (https://github.com/beyond10x/ess/issues/537).
- An `ess-composition/1` document carrying `conformances` with a `null` value (`conformances:`,
  `conformances: ~`, JSON `null`) is refused as `unsupported_format`, as `conformances: []` is,
  instead of reading as a document without the key and compiling. `/2` and later read a `null`
  `conformances` as the absent key, as before (https://github.com/beyond10x/ess/issues/525).
- No ESS crate depends on `serde_yaml` or `unsafe-libyaml` any more, so `cargo deny check
  advisories` in a crate that depends on ESS no longer reports RUSTSEC-2024-0449. YAML now goes
  through one new crate, `ess-yaml` (`crates/specify/ess-yaml`), which every other crate names
  instead of a YAML library (the `infra-*` crates through `ess_primitives::yaml`). Its backend is
  `serde_norway` 0.9.42, a stopgap: a maintained fork of `serde_yaml` 0.9 that reads every
  committed document to the same values and writes the same bytes, so no accepted document,
  diagnostic or generated byte changes. An ESS-owned parser and emitter are planned behind the
  same API (`docs/design/yaml-parser-replacement.md`,
  https://github.com/beyond10x/ess/issues/541).

- `ess generate synthesize --target go` emits a module that builds when bounded contexts reference
  each other in a loop, for example a command outcome in `publish` refusing with an error declared
  in `session`, `session` referencing `subscription`, and `subscription` referencing a type of
  `publish`. Each bounded context had its own package under `types/`, so those packages imported
  each other and `go build` failed with `import cycle not allowed`. The bounded contexts of one loop
  now share one package, named by their package names joined (`types/publishsessionsubscription/`),
  with one file per bounded context and a file of its own carrying the package's documentation
  and the one `Unimplemented` stub their owed seams are methods of. A declared name two of them
  share is repaired with `_`, as within one bounded context. Every bounded context outside a loop
  keeps its own package, and a model whose references form no loop keeps its Go output byte for
  byte.
- `ess verify conform mutate` no longer reports a `precedence-swap` equivalent when a binding's
  failure policy treats its two refusals differently. Two branches refusing with the same error
  and no payload were called an identical answer (`identical_answer`, `ESS-MUTATE-005`) even
  where a binding invoking the command dropped one and escalated the other, or ended a bounded
  retry on one alone (`final`), so the swap changed what the binding published and still scored
  `equivalent`, and with `--scenarios` an authored scenario that saw the escalation killed
  nothing. Such a swap now carries no `identical_answer` and is scored as any other
  (https://github.com/beyond10x/ess/issues/515). A model whose bindings answer both refusals
  alike, or that has no binding on the command, keeps its report byte for byte.

## [0.59.0] — 2026-10-11

### Added

- `ess-scenario/5`: an authored act states the caller its command is sent as, under `caller:`,
  each attribute value a literal of its declared type or `{$instance: name}` for an instance
  arranged with `setup:`. A command that records `{caller: account_id}` now runs from an authored
  scenario on the `interpreted` target and the generated Go and TypeScript runners. `ess verify
  conform author` refuses an attribute the act's `actor:` does not declare (`ESS-AUTHOR-013`), a
  required attribute the command reads that the act leaves unstated (`ESS-AUTHOR-014`), and an
  instance captured at run time (`ESS-AUTHOR-015`), naming the attribute and the command. An act
  with no `caller:` sends none and its suite keeps its bytes; `ess-scenario/1` to `/4` refuse the
  key. A suite step that reaches a caller attribute nothing supplied is still `unsupported`, now
  with a reason naming the attribute and `caller:` in the text and JSON reports, where it said the
  model left the value to the implementation.

### Changed

- `ess verify conform synthesize` writes the scenarios of a command whose branches a stored field
  of its subject selects (`when_subject:`) even when no view observes that field, as for a record
  the modelled system never lets anyone read back. It refused each such success, refusal,
  transition and wrong-state scenario with `ESS-SYNTH-001` ("requires an immediate unfiltered
  identity/state/fact view"), although it already arranges the row through the creating command
  and its `sets:` mapping. The scenario now observes what the declared views publish, its
  outcome, error and events are the evidence for the rest, and the note that a scenario observes
  only part of its subject now covers these scenarios too and names the fields no view publishes.
  The absent-subject send asserts that no row appeared only through an immediate view, and without
  one keeps its no-event assertions. A model with an immediate view covering the guarded fields keeps
  its suite byte for byte; one whose only covering view is `eventual` gains that absent-subject
  send, which it used to refuse (https://github.com/beyond10x/ess/issues/496).

### Fixed

- `ess verify conform synthesize` honours a `when_related:` guard that reads a member of a struct
  input (`team != input.key.team`) when that input names the command's subject and is sent as the
  captured instance an earlier step created. The related row was chosen against a key the search
  made up, so the scenario for the accepting branch sent a row in another team and expected
  success, and the `interpreted` target failed it. The row is now chosen against the key the
  subject was created under. A struct sent as a literal keeps its scenarios byte for byte
  (https://github.com/beyond10x/ess/issues/521).

## [0.58.0] — 2026-10-10

### Added

- `ess/24`: a `kind: struct` type, and a command with a non-empty `response:`, may declare
  `undeclared_fields: ignored`, so the record admits fields it does not declare while every
  declared field stays required and typed. On a command it governs the response only. `refused`
  is the default, and a specification that does not write the key keeps its IR bytes and compiled
  digest. `ess specify validate` refuses the key at its line on a command without `response:`
  (`missing_declaration`), on an event, an error and every other declaration, and under an
  earlier format, naming `ess/24`. The IR carries it on the command and lists the open structs
  beside `types` (https://github.com/beyond10x/ess/issues/500).
- `ess generate` projects `undeclared_fields: ignored`: the JSON Schema tree, OpenAPI and
  AsyncAPI write `"additionalProperties": true` at a command response declared `ignored` and at
  every object of a struct declared `ignored`, wherever it is reached; every closed object keeps
  `false` and its bytes. The generated documentation says so on the command and on the struct.
  `ess verify diff` names the move as `type/<name>/undeclared-fields-changed` or
  `command/<name>/response-undeclared-fields-changed` in the new `ess-diff/18`, never
  `unclassified-changed`: opening is `expanded`, so an opened struct is `breaking` for readers of
  an output use and an opened response `breaking` for readers; closing is `narrowed`, `breaking`
  for callers of a struct's input use and for its stored use, and `compatible` for a response.
  Earlier delta formats refuse it written or read (https://github.com/beyond10x/ess/issues/500).
- `ess-conformance/48` (`/49` with coverage): `expect_direct_response` and
  `expect_response_payload` carry `undeclared_fields: ignored` for an opened response object and
  `undeclared_fields_ignored` for the opened struct declarations it reaches, each left out when
  closed. The native, Go and TypeScript observers admit an undeclared key at exactly those objects
  and keep every declared field's presence and type check; a closed response, a closed sibling
  struct and a union still fail an undeclared key (`ESS-CF-PAYLOAD`). Readers through `/47` refuse
  a `/48` suite by version, every reader refuses either member under a lower major, and a suite
  without an opened object keeps its bytes and format. A one-time response that is opened is
  refused at synthesis by name (https://github.com/beyond10x/ess/issues/500). An authored
  `response:` literal and a response-mapped event field are compared with the returned value by
  their declared fields at an opened struct, in all three runners, so an extension member is never
  read; a literal that names an undeclared member is refused as before. A retained-result replay
  or a complete-subject snapshot over an opened response or struct is refused at synthesis by
  name, because both observers compare a closed record.

### Changed

- An authored scenario is judged by the command's precedence plan, as the model interpreter
  answers. Two acts accepted before are refused, as `ESS-AUTHOR-041` naming the branch that answers
  first: one claiming an `exists: false` branch over a stored reference where an input refusal's
  guard holds, and one claiming a `when_related:` or row-set branch read among the accepting
  branches where an accepting `when:` declared before it holds. In both cases the interpreter
  answered the other branch, so the act could not pass.
- A synthesized external witness no longer refutes a `when_related:` refusal that the command's
  precedence plan reads after the external branch: one declared after it among the accepting
  branches, which the external branch answers before. A suite for such a command can change bytes:
  the witness may now be one that refusal's predicate holds on. The model interpreter passes the
  old witness and the new one.

## [0.57.0] — 2026-10-09

### Added

- `ess-cli/2`: a CLI presentation binding may leave out the `config` and `output` globals; `state`
  is still required. `ess specify cli` compiles it to `ess-cli-plan/2`, which leaves out an
  undeclared global's key and never writes `null`. `ess generate cli` defines no flag for an
  omitted global, and a CLI without `output` writes JSON only. An `ess-cli/1` binding still
  requires all three globals and compiles to the same `ess-cli-plan/1` bytes as before
  (https://github.com/beyond10x/ess/issues/481).
- `ess-diff/15`: `ess verify diff` names a domain added to or removed from `system.yaml` as
  `domain/<name>/added` (compatible) or `domain/<name>/removed` (breaking for callers and
  readers), where it reported `system/<name>/unclassified-changed`. A purely additive revision now
  passes `--fail-on breaking-or-unknown`, and `ess verify impact` reaches only the domain's own
  constructs. A delta carrying a domain change is written as `ess-diff/15`; earlier formats refuse
  it (https://github.com/beyond10x/ess/issues/469).
- `ess-conformance/46` (`/47` with coverage): a command response that reaches a `String` newtype
  with `alphabet:`, `prefix:` or value invariants keeps its success scenarios, where synthesis
  refused them as `ESS-SYNTH-001`. The scenarios carry the type's rules as constraints, and the
  native, Go and TypeScript runners fail a returned value that breaks one (`ESS-CF-PAYLOAD`). A
  record invariant or a reading on a response type stays refused by name. Suites without a
  constrained response keep their bytes and format
  (https://github.com/beyond10x/ess/issues/499).

### Changed

- `ess-diff/16`: `ess verify diff` rates a change that moves a command input's wire form between a
  value, an object and an array as breaking for callers, where it rated it unknown and
  `--fail-on breaking` passed it. That covers an input field retyped (`String` to a record, text to
  `List` or `Map`, and back) and a same-name type redefined so a use in an input moves (a `String`
  newtype redefined as a struct, a struct member retyped to a list). The delta records the shapes
  before and after; earlier formats refuse it. A move within one wire form, `Json` on either side,
  and a type with no input use keep their answer, format and bytes.
- `ess-diff/17`: `ess verify diff` rates three changes that refuse an existing caller as breaking
  for callers, where it rated them unknown and `--fail-on breaking` passed them: an added input
  whose type is not `Optional`, an added refusal, and a refusal whose `when:` guard changed so it
  now refuses an input the earlier revision accepted. An input the earlier revision already
  refused, by any refusal under any name, does not count, and neither does an enum value it did
  not declare. The two refusals are decided only where every outcome of the earlier revision, and
  each up to the refusal in the later one, is a plain `when:` or `otherwise` branch the mutation
  audit's satisfiability check decides; anything else stays unknown. The delta
  records `narrows` (`required-input`, `refusal-added`, `refusal-widened`) beside the answer;
  earlier formats refuse it. An added accepting outcome, an added `Optional` input and every other
  delta keep their answer, format and bytes (https://github.com/beyond10x/ess/issues/514).

- `ess specify validate` refuses a domain, command or view wire name that contains `/`, or is `.`
  or `..`, as `path_segment_wire_name` (`ESS-DOMAIN-012`, `ESS-COMMAND-012`, `ESS-VIEW-012`), naming
  the declaration and the wire name. Such a name was copied into every generated HTTP path as it
  was, so it could address another route. Views are refused whether or not a network component
  serves them. Dots inside a name stay accepted.
- Validation refuses a refusal whose `when:` always holds (`when: true` beside `error:`), as
  `ESS-COMMAND-004` naming the branch, with the hint to give it the condition it refuses on or to
  drop `when:` and declare it as the default refusal. Such a refusal had no one step in the
  precedence order: beside another refusal that held, the model interpreter answered the other
  refusal, while Entity Runtime and the Rust and Go targets answered this one. An accepting
  `when: true` branch is unchanged (beyond10x/ess#489).
- In `ess-cli/1` and `ess-cli/2`, `null`, `~` and `""` as a global's flag are refused with an error
  naming the global; before, they were read as a flag called `null`
  (https://github.com/beyond10x/ess/issues/481).

### Fixed

- `ess verify conform synthesize` keeps the `external:` and success scenarios of a command that
  has an input no guard reads whose newtype invariant refuses the default witness, beside several
  string guards on another input. They were refused with `ESS-SYNTH-003` ("no candidate of the 4
  tried"). The candidate search now starts that input at the first value its invariant admits,
  instead of varying it last and dropping every candidate before it. That value is the one the
  search reached first before, so suites the search already served keep their scenarios
  (https://github.com/beyond10x/ess/issues/511).
- `ess verify conform run --target interpreted` decides a command with a current-time (`now`)
  guard, where it answered every scenario of that command `unsupported`, authored ones included.
  The interpreter decides at the instant of the step being executed, which is also the instant
  that step's `now_offset` values resolve against. It reads that instant once per decision.
  The interpreted run reads no machine clock: its wall is the fixed
  `now_offset::earliest_run()` instant, so two runs print the same report. The text report now
  prints the diagnostic under an `unsupported` scenario, as it already did under an `error` one,
  so a guard the target cannot decide is named. The library adds `Runner::command_clock`, a
  command clock that reads the runner's step instant
  (https://github.com/beyond10x/ess/issues/510).
- `ess verify conform mutate` scores a guard mutant on a branch carrying both `when:` and
  `when_subject:` as `equivalent` (`ESS-MUTATE-005`) where its mutated `when:` can hold only with an
  input field absent that the `when_subject:` predicate needs to compare: such a comparison is
  `Unknown` on every row, never `True`, so the branch is selected on no row and no scenario can
  take it. `when: defined(expected_version)` beside `when_subject: version != input.expected_version`,
  negated to `not defined(expected_version)`, was reported `unwitnessed` (its suite refused the
  branch with `ESS-SYNTH-003`). The entry's `unsatisfiable_guard` names the mutated `when:` and the
  stored predicate together. A stored predicate that can still hold, through a test reading no
  absent input or through another disjunct, keeps its scoring, and a failed scenario still kills
  the mutant.
- `ess verify conform mutate` scores a `precedence-swap` of two branches that answer alike as
  `equivalent` (`ESS-MUTATE-005`), where it reported a survivor no implementation could kill:
  the same error, the same or no payload, and neither branch changing state, setting or emitting
  anything. The entry names the shared answer as `identical_answer`, apart from
  `unsatisfiable_guard`, which still means only that the two guards never overlap. A failed
  scenario still kills such a mutant. Two refusals that differ in error, payload or effect keep
  their scoring. A report or manifest carrying `identical_answer` is the new
  `ess-mutation-report/5` or `ess-mutation-manifest/5`, and one carrying none keeps its earlier
  version and bytes; an earlier manifest carrying it, `/4` included, or one carrying it on a mutant
  that is not a `precedence-swap`, is refused
  (https://github.com/beyond10x/ess/issues/517).
- Synthesis writes the `wrong_state` scenario of a command whose `when_subject:` sibling
  quantifies over an input list and compares its elements with the row, such as
  `not (exists audience in input.aud: audience == {fact: client_id})`. The candidate search drew
  that list from the input guards alone, so no candidate held the row's value and the scenario
  was refused as `ESS-SYNTH-003`, whatever the row. Where no candidate is found, the search now
  tries lists grounded on the row's values. Each sibling is still refuted through any one of its
  conjuncts (`when:` or `when_subject:`). A scenario where every row and input leave some sibling
  with all its conjuncts holding is still refused with `ESS-SYNTH-003`. Suites the first search
  already served keep their bytes (https://github.com/beyond10x/ess/issues/516).
- The doc comment on the generated Rust `Generated<P>` bundle names `TryContext` and its legacy
  `Context` blanket adapter only where the same synthesis emits them. Where no generated behaviour
  asks the context anything (for example when every command with an `external:` outcome is owed),
  it named two traits the crate does not have. Modules that emit them keep their bytes; no type,
  trait or signature changes.
- The Go and TypeScript runners that `ess verify conform synthesize --target go|typescript`
  generates admit a suite whose shapes hold `json`. A model with a `Json` field synthesized such a
  suite, and both runners refused it at admission with `suite admission: <Command>/outcome/<name>:
  unknown primitive`. A `json` value is compared structurally, as the Rust runner compares it.
- The test suites remove every scratch directory they create under `TMPDIR` when its guard
  drops, panics and read-only fixtures included; directories a process-lifetime cache holds live
  under `CARGO_TARGET_TMPDIR`. An `ess-xtask` check runs a set of suites with an empty `TMPDIR` and
  names any prefix left behind.
- Synthesis no longer overflows the stack on a command with two identity guards over a
  self-reference. A search for a row beside the arranged entity is cut only where it re-enters
  itself, and the nearest Optional reference is left out before synthesis refuses; models that
  synthesized before produce the same suites (https://github.com/beyond10x/ess/issues/474).
- A refusal whose guard reads only the input id gets a witness again: the stored-row half of the
  scenario is searched with that id fixed, and is dropped when no stored row meets the guard,
  instead of failing `ESS-SYNTH-019` (https://github.com/beyond10x/ess/issues/479).
- Arranged and steered creations take distinct identities per distinction, and boundary rows no
  longer re-send the first identity. A scenario that would still create one literal id twice with
  no delete between is withdrawn as `ESS-SYNTH-001` naming it
  (https://github.com/beyond10x/ess/issues/480, https://github.com/beyond10x/ess/issues/471).
- `ess verify conform synthesize --component <c> --scenarios <dir>` lists an authored scenario
  that drives a command, event or view the component does not realise as `outside:`, as it does a
  generated one, where it filed it in the component's suite and the scenario could only fail. The
  summary counts only the authored scenarios the suite keeps
  (https://github.com/beyond10x/ess/issues/513).
- The text conformance report prints `<check code>: <cause>` under each scenario that ended in
  error; the JSON report is unchanged (https://github.com/beyond10x/ess/issues/471).
- Synthesis witnesses every `any:` and `all:` of an input guard once per child at any depth, not
  only at the top level, so the `guard-connective` mutant of an `all:` nested in an `any:` (or the
  reverse, or one under `not:`) is killed. A per-child input none of the guard's own candidates
  provides is solved for directly, so an `any:` of four three-way `all:`s is witnessed at every
  child; one no search finds is an `ESS-SYNTH-022` refusal beside the scenario that names it,
  rather than a child skipped silently. A child that cannot decide the connective alone is not
  refused: its text literals contradict the input it would need (`starts_with "AB"` beside
  `starts_with "A"`, which the longer prefix implies). `ess verify conform mutate` decides `defined` tests of
  `Optional` input fields, so a `precedence-swap` of two branches no input selects together, such
  as `defined(x)` and `not defined(x)`, is `equivalent` rather than `survived`. Suites for guards
  with only top-level connectives are unchanged (https://github.com/beyond10x/ess/issues/501).

## [0.56.0] — 2026-10-07

### Added

- Entity Runtime lowering targets entity-core 0.28.0. A String type's `alphabet` lowers to
  `alphabet` on every string field, argument and member it reaches, and nested alphabets lower to
  their intersection. `<text>.count` lowers to `<path>.count`, counted in Unicode scalar values.
  Still refused by name: an alphabet on a declared response field, a text literal outside its
  field's alphabet, or nested alphabets that share no character (`AlphabetUnsupported`), and a
  text length read through a quantifier element or a union payload (`TextLengthUnsupported`)
  (https://github.com/beyond10x/entity-runtime/issues/54).

### Changed

- Validation refuses an accepting `when:` branch or an `external:` branch declared before a branch
  the held state selects (`when_subject:`, `when_subject_state:`, `when_state_changes:`) in the
  same command where one request can satisfy both input guards, as `ESS-COMMAND-004` naming both
  branches, with the reorder as the hint. An `external:` branch with no input guard can always
  overlap, and so can guards the finite prover does not separate (an open `Integer` or `String`,
  an `Optional` input). Where both guards held, the model interpreter and Entity Runtime answered
  the first declared branch and the Rust and Go targets the held-state branch, as the precedence
  order says. Declared held-state first, every consumer answers alike, and reordering changes no
  answer. A specification that declares them the other way round no longer validates; to fix
  it, declare the held-state branch before the accepting or external one
  (https://github.com/beyond10x/ess/issues/486).
- Generated Rust type libraries (`ess generate types`, `ess generate schema types-bundle`) no
  longer force `serde_json/arbitrary_precision` onto every consumer. The manifest declares a
  default-on `exact-numbers` crate feature that enables it, and only where the realized types hold
  JSON numbers in `serde_json::Number` or `serde_json::Value`, or decode through a `Value` a union
  whose alternatives can hold a number. Depending on the library with `default-features = false`
  gives binary64 numbers. `types-report.json` names each affected value under the new
  `rust_exact_numbers` obligation, and the `integer` obligation now says it is exact only with
  that feature.
  Regenerating changes `Cargo.toml` and the Rust `types-report.json`, so committed generated output
  differs until it is regenerated (https://github.com/beyond10x/ess/issues/483).
- `ess generate` writes `ess-output-state/3`: a settled `.ess-output/state.json` no longer records
  the output root's absolute path (`root`) or its device and inode (`directory`); only a checkpoint
  with a pending transaction carries them, for recovery. The reader accepts `/1`, `/2` and `/3`. A
  write-mode generation that finds a settled `/1` or `/2` record rewrites it as `/3` even when no
  file changes, so committed records change once; `--check` does not report that as drift and
  prints one warning naming `root` and `directory`. Releases before this one refuse a settled `/3`
  record before writing, in write and `--check` mode, with
  `error: invalid output state: missing field 'root'` (exit 1): a CI job pinned to an older `ess`
  fails from the first commit of a `/3` record, so move such a pin together with the regeneration
  (https://github.com/beyond10x/ess/issues/484).
- Generation no longer replaces an owned file whose bytes differ from what `.ess-output` records,
  in the folder that generated it as well as in a clone. It refuses before writing, naming the files
  and the re-enroll route: move them aside, remove `.ess-output`, run `ess generate output adopt`
  once per recorded owner, then regenerate. A missing owned file is still recreated.
  `ess generate --check` names such a file with that route, and the single-file `--check` routes
  refuse with it. A commit that updates generated files without their `.ess-output` record now
  refuses regeneration instead of being repaired (https://github.com/beyond10x/ess/issues/484).
- A leftover `.ess-output/state.next` (never authoritative) is removed by every write-mode
  command that finds the root settled, and `ess generate --check` reports one; recovery and
  adoption close with an `ess-output-state/3` checkpoint
  (https://github.com/beyond10x/ess/issues/484).

### Fixed

- Concurrent `ess generate` runs that create different new output roots under one directory, such
  as a shared `$TMPDIR`, no longer refuse each other as `output ownership busy`. A run locks only
  the root it creates exclusively, and its ancestors shared; two runs creating the same root still
  exclude each other (https://github.com/beyond10x/ess/issues/485).

## [0.55.0] — 2026-10-06

### Added

- `ess generate cli` admits a CLI result field typed `Json`, alone or under `Optional`, `List` or
  a `String`-keyed `Map`. The compiled plan carries a `json` shape; the generated adapter writes
  the value as JSON rather than JSON text, and its result check accepts any JSON value there and
  refuses a reply outside the declared shape as `cli_result`. An input or error field carrying
  `Json` is refused, naming result fields as where it is admitted; a reader without the `json`
  shape refuses such a plan as an unknown variant. Generated CLI packages carry new `src/wire.rs`
  bytes, so `ess generate cli --check` reports drift until they are regenerated
  (beyond10x/ess#468).

### Changed

- A `{generated: true}` payload value of type `Optional<T>` is now supplied by the
  implementation: generated Rust and Go behaviours read it from a new context port method,
  `generate_optional_<t>` returning `Option<T>` (`try_generate_optional_<t>` on `TryContext`) and
  `GenerateOptional<T>` returning `*T` (`TryGenerateOptional<T>` on `FallibleContext`), instead of
  always filling it absent. A context that implements the port must add the method. The generated
  demonstration context answers it absent. An event field nothing sets stays absent and asks no
  port (beyond10x/ess#467).

## [0.54.0] — 2026-10-06

### Added

- Source format `ess/23`. `ess specify formats [--since ess/N] [--format text|yaml|json]` lists
  every format the build implements, what each added and the release that introduced it, from
  the same `FORMAT_HISTORY` table that generates the `ess/` table of the spec-versions page; the
  `unsupported_format_version` hint names the command (beyond10x/ess#460).
- From `ess/23`, an `updates:` whose `sets:` writes the entity's identity re-keys the record: the
  row comes to rest under the identity written, every other field is carried over and the old
  identity names nothing. The command declares its collision refusal through `when_related`; the
  write is refused by name beside `compensates:`, in a create-or-update pair, on a
  relation-carried entity and on a struct identity. Generated Rust puts the renamed row before
  deleting the old one; Go, Web and Clap refuse it with `MissingRepresentation` and Entity
  Runtime with `IdentityChangeUnsupported` (beyond10x/ess#429).
- From `ess/23`, `{subject: state}` reads the lifecycle state the record held before the outcome,
  in error payloads, event payloads and `sets:`; refusal scenarios that arrange a state compare it
  (beyond10x/ess#458).
- From `ess/23`, `deletes:` takes `instances:`, removing every row a filter selects, and an
  `affects:` entry may declare `deletes: <Entity>` over an entity of the outcome's own domain,
  also beside a `deletes:` subject. A deleting entry over another domain's entity is refused,
  naming the one-binding-per-receiving-domain idiom (beyond10x/ess#452).
- From `ess/23`, an enum may declare typed variant attributes; guards, invariants and view filters
  read `<fact>.<attribute>`, lowered to variant membership with the evaluator's three-valued
  answers. Projections carry `x-ess-attributes`, a docs table and Rust, Go and TypeScript
  accessors that answer wire spellings; `ess verify diff` reports an attribute change as
  unclassified (beyond10x/ess#450).
- A binding `mapping:` may fill a `Boolean`, `Integer` or `Decimal` input with a constant, typed by
  the `sets:` rule; suites, the interpreter, AsyncAPI (a `Decimal` as its decimal string), docs
  and generated Rust and Go adapters carry the typed value (beyond10x/ess#445).
- Suite formats `ess-conformance/44` and `/45`: an act that claims one event N times needs N
  occurrences, and the claims are matched to occurrences as a set, identically in the Rust, Go
  and TypeScript runners, so the order they are written in never decides the verdict
  (beyond10x/ess#427).
- `ess generate --check` regenerates in memory and compares with `--out`, writing nothing; it
  exits 1 naming each edited, missing or no-longer-generated file and a missing or stale
  `.ess-output` record, so passing means plain `ess generate` changes nothing (beyond10x/ess#435).
- `ess specify validate --format json|yaml` reports `completeness`: constructs synthesis gives no
  scenario, scenarios outside the new `--component`, unanswered questions and their counts. Only
  json and yaml run synthesis to answer; text output and the exit status are unchanged
  (beyond10x/ess#434).
- `ess specify validate` warns `ESS-ENTITY-019` for a stored field typed as one entity's named
  identity that no relation carries, and `ESS-COMMAND-019` for a `when_related` row settled by
  that type alone; warnings go to stderr and JSON, and the hint offers `owns` only for a field
  typed exactly as the identity (beyond10x/ess#437).
- Aggregate synthesis witnesses a list parameter over a group key and a window the caller
  resolved into instants, with rows on and either side of each bound that only the bound refutes;
  OpenAPI states a `List` view parameter as `style: form`, `explode: true` (beyond10x/ess#438,
  beyond10x/ess#439).
- Synthesis sends an input refusal guarded by the held state in the unknown-instance and
  wrong-state scenarios, sends a plain input refusal for an unknown identity beside stored-row
  branches, and sends the overlap of two input refusals requiring the first declared
  (beyond10x/ess#454, beyond10x/ess#455).
- From `ess/23`, a refusal selected by `when_subject: {predicate: …}` asserts the whole record
  unchanged, and a predicate on `state` is witnessed in each state it claims; the ESS-COMMAND-004
  hint names the state-predicate form (beyond10x/ess#461).
- From `ess/23`, an `affects:` entry may write one record per element of an input list:
  `each: {in: input.<list>, as: <name>}` with `instance: <name>.<member>` updates the record an
  element names when it is held and creates it in the initial state when not, and `sets:` may
  read `<name>.<member>`. It is admitted only where a declared `distinct:` keeps that member
  distinct, and refused beside `where:`, `moves:` or `deletes:`, without a subject and below
  `ess/23`. The interpreter executes it and the suite checks held, new and decoy rows; Entity
  Runtime and the code targets refuse it by name (beyond10x/ess#459).
- From `ess/23`, a row-set selector that compares with the input is decided on a command that
  also names an existing record through the input: an update, a delete or an upsert; below
  `ess/23` such a branch stays refused (beyond10x/ess#462).
- From `ess/23`, synthesis scopes a row-set selector by an equality on a `String` or `Uuid`
  member of a struct identity (`at.region == input.place.region`), reads each row identity member
  by member and arranges decoys under other identities; the whole-struct `at == input.place`
  stays `ESS-COMMAND-002` (beyond10x/ess#463).
- `ess-cli/1` binds a trailing argument list: `source: {kind: trailing}` on one required
  `List<String>` field per command takes every argv word after the first `--`, verbatim, never
  parsed as options or JSON, and `[]` when nothing follows. Positionals are filled only before
  `--`, and help renders `[-- <field:args>...]`. Other shapes and a second trailing source are
  refused; a non-UTF-8 word is `cli_parse`, exit 2. No format change: existing bindings compile
  to the same plan, and an older ess refuses the kind by name. Generated CLI packages carry new
  `src/wire.rs` and `src/runtime.rs` bytes, so `ess generate cli --check` reports drift until
  they are regenerated (beyond10x/ess#466).
- Guides and design notes for requests answered with an existing idiom: adoption modes and which
  generated files to commit (beyond10x/ess#436, beyond10x/ess#435), read-API view idioms for
  derived values, the latest correlated row, per-key totals, units, order-dependent values and
  single-source views (beyond10x/ess#441, #442, #443, #444, #446, #447), which branch answers
  and a record unchanged in several states (beyond10x/ess#454, #456), rules stored as data
  (beyond10x/ess#451), text shapes without patterns (beyond10x/ess#449), a replica read
  (beyond10x/ess#432), what a specification promises when commands race (beyond10x/ess#453), a
  view field derived from the lifecycle state (beyond10x/ess#457), reading stored state from the
  command a binding invokes (beyond10x/ess#440), and generated case-record domains
  (beyond10x/ess#426).

### Changed

- `ess specify validate` reports every predicate that does not parse, each at its declaration
  with a line, beside the file's other refusals; a declaration with an unparsable predicate is
  withheld whole. New validation names `unparsable_predicate` (`ESS-SPEC-012`) and
  `null_comparison` (`ESS-SPEC-017`) keep the `SPEC` family (beyond10x/ess#448).
- A membership operand naming a parameter or an input (`queue_id: {in: param.queues}`) is refused
  as `type_mismatch` in every format; it was read as literal text. The hint names `exists` for a
  list and `==` for a single value (beyond10x/ess#438).
- A refusal of an existing generated output names the file, relative to the output root, and the
  `ess` release that refused it (beyond10x/ess#433).
- Refusals name the repair: a Boolean-looking enum variant says "quote it", a Boolean literal
  over a variant names the variant, and a coverage proof that gives up says why
  (beyond10x/ess#426).
- An `affects:` entry with neither `where:` nor `each:` is refused as `missing_declaration`, and
  the published schema no longer requires `where` on an entry (beyond10x/ess#459).
- In every source format a row-set branch arranges its decoys both before and after the selected
  rows, so a target that keeps only the newest or the oldest record per compared value fails;
  four `ess/22` suites gain steps, with unchanged scenario ids and refusals (beyond10x/ess#463).
- A command whose external branch is claimed, in every state it is taken from, by a held-state
  branch with no input guard (`committed: when_subject_state: Validated` declared beside an
  external `stale` from `Validated`) gets named refusals for that branch (`ESS-SYNTH-003`) and
  for the states reached only through it (`ESS-SYNTH-004`), where earlier releases wrote
  scenarios the precedence order answers otherwise. To keep the scenario, give the held-state
  branch an input guard the external case does not meet (beyond10x/ess#464).

### Fixed

- On macOS, regenerating over an output the OS labelled `com.apple.provenance` succeeds and
  leaves it unchanged: output ownership admits that label by exact name, and every other
  `com.apple.*` attribute, `com.apple.quarantine` included, is still refused (beyond10x/ess#433).
- Synthesis binds a view parameter from the field its filter compares it with, including a
  differently named parameter and a member of a literal struct identity (beyond10x/ess#428).
- The caller-swapped run draws a fresh value for every identity it sends, in every member of a
  struct identity and for an instance a command addresses without creating it, and every copy
  follows (beyond10x/ess#430, beyond10x/ess#465).
- Below `ess/23`, bulk-removal refusals keep their 0.53.0 wording and no longer cascade into
  "declares no outcomes".
- The reference interpreter answers an upsert guarded by a row set through the row sets first,
  then the creation, when the record is absent; an update or delete with no creation branch keeps
  its unknown-instance answer (beyond10x/ess#462).
- No synthesized scenario creates an identity a row already carries, a creating branch of a
  row-set command no longer arranges its sibling update's record, and a stored identity no longer
  leaves a row predicate that does not read it undecided (beyond10x/ess#463).
- Synthesis no longer writes an external branch's scenario on a row and input that a held-state
  guard (`when_subject`, `when_subject_state`) or a `when_related` guard claims, whatever the
  declaration order: it finds a row and input no such guard claims, reading the branch's own
  `when:` as a row guard, or refuses the scenario naming the guards (`ESS-SYNTH-003`). Rows
  arranged through an external branch follow the same rule, and a state reached only through
  one is arranged through it. An external branch naming no subject of its own is sent the
  arranged row's identity, and one beside a `when_related` guard that reads a stored reference
  is refused by name. Suite bytes change only for scenarios such a guard claimed, which the
  reference interpreter failed (beyond10x/ess#464).
- The version history lists `ess-mutation-report/4` and `ess-mutation-manifest/4` as shipped in
  0.53.0; it called them unreleased.

## [0.53.0] — 2026-10-05

### Added

- Synthesized Rust and Go network components include ephemeral in-memory stores and executable
  server entry points, with `--listen`, explicit `--callers` selection and optional same-origin
  static files. Startup refuses unresolved reachable obligations. The default authenticates no
  caller; `actor-header` is an explicit demonstration mode. Generated Rust libraries retain their
  dependency-free default and WASM support; the native server dependencies support Rust 1.85
  (beyond10x/ess#318, beyond10x/ess#314).

- Experimental `ess-protospec/1` models finite communicating peers, typed scalar messages,
  bounded channels, logical timers and safety properties. `ess specify protocol` validates and
  compiles the sidecar; `ess verify protocol` simulates, replays observations and explores a
  declared finite scheduling profile. Native Rust adapters keep implementation observations
  distinct from model traces, with explicit inconclusive results for missing evidence or exhausted
  bounds. [Runnable examples](examples/protocols/README.md) cover terminal-response flushing and
  an RFC 3261 rejection with a lost ACK; existing ESS and conformance-suite formats are unchanged.

- Source format `ess/22` extends the expression vocabulary: a comparison operand may be the
  explicit fact `{fact: <path>}` or a bare typed root (beyond10x/ess#225), one fact moved by one
  constant (`upper <= lower + 5`, `expires_at <= issued_at - 24h`), the UTF-8 byte length of a
  `String` (`label.utf8_bytes`, beyond10x/ess#233), and two `Timestamp` facts compare as instants
  (`as: timestamp`). Suites carrying these forms are `ess-conformance/40` and `/41`; the Rust, Go
  and TypeScript runners share one vector file per form.
- A command guard may hold an instant to a weekly calendar window at UTC or a fixed offset,
  `window: {at: now | <Timestamp>, days, from, to, offset}`; a named time zone is refused, so a
  window does not follow daylight saving (beyond10x/ess#244).
- An `external:` refusal marked `compensates: true` changes the one record it addresses, by
  `moves:` or `updates:`, before answering its error; every unmarked refusal still changes nothing
  (beyond10x/ess#197).
- `distinct: {in, as, by}` holds when no two elements of a list share a key, compared exactly or
  as instants, with the key kind written back (beyond10x/ess#237).
- A string operator may compare with a view parameter, `{param: <name>}`, or a command input,
  `{input: <name>}`; generated Rust and Go view queries apply String parameters through the query
  decoder (beyond10x/ess#200).
- `when_related: {entity, where, …}` tests the rows a selector selects with `exists`, `count` or
  `forall`, and `{related: {entity, where, field}}` reads one field of the one row a selector
  selects; synthesis writes the uniqueness, decoy and `unknown_instance` scenarios
  (beyond10x/ess#228, beyond10x/ess#299).
- `sets:`, `payload:` and `else:` read dotted input paths, `input.<path>`, of struct inputs
  (beyond10x/ess#233).
- `now` reads one decision instant per command, recorded in `ess-history/2`, and is admitted over
  stored subject and related rows (beyond10x/ess#244).
- An aggregate may declare `where:`, the rows of its group one measure reads; suites observe
  conditional measures at `ess-conformance/38` and `/39` (beyond10x/ess#363). Synthesis selects
  aggregate groups by parameter and by lifecycle state alone (beyond10x/ess#361,
  beyond10x/ess#362).
- An event binding may carry a payload condition, evaluated in every lane, and
  `expect_no_invocation` holds where it is false (`ess-conformance/36`, `/37`;
  beyond10x/ess#268, beyond10x/ess#194). `on_failure:` may select its policy per refusal of the
  invoked command (beyond10x/ess#269). Synthesis accounts for bindings in arrangement, flow and
  drop, and admits flow into a command with a `wrong_state` branch (beyond10x/ess#266,
  beyond10x/ess#267).
- A union variant may be declared with no payload, written on the wire as its tag alone
  (beyond10x/ess#418).
- Explicit synthesis seeds arrange stored states no command reaches, carried by
  `ess-conformance/42` and `/43` (beyond10x/ess#413).
- An actor's `may:` may name a view (beyond10x/ess#286).
- An `affects` entry may move the records it selects (beyond10x/ess#229).
- Related reads follow Optional references and two hops (beyond10x/ess#285); a command may guard
  on several related rows (beyond10x/ess#283); `when_related` may read through an Optional input,
  checked only when present, or through a stored subject field (beyond10x/ess#304).
- `ess verify conform web` emits a browser conformance product, and one-time response values get
  non-disclosure checks (beyond10x/ess#389).
- `ess-transport/2` binds parameterized NATS subjects to required String payload fields
  (beyond10x/ess#391).
- `ess verify diff --compatibility` and `--fail-on` gate on breaking changes, written as
  `ess-diff/14` (beyond10x/ess#290).
- Declared known failures (`ess-known-failures/1`) are counted apart in conformance and mutation,
  so one known-failing baseline scenario no longer refuses a run (beyond10x/ess#294,
  beyond10x/ess#296).
- Mutation emits `sets-drop`, `outcome-order-flip`, the comparison-flip arms and `emit-swap`, and
  `--component` scopes emit and collect (beyond10x/ess#212, beyond10x/ess#236,
  beyond10x/ess#295).
- The explorer draws commands guarded by `existing_instance`, `subject_state` and stored-row
  conditions, reaches `.count` boundaries and `example:` values, draws Optional inputs, and can
  restart the target process (beyond10x/ess#221, beyond10x/ess#223, beyond10x/ess#293,
  beyond10x/ess#297).
- `ess specify validate` refuses an authored scenario step whose expected outcome the guards
  decide otherwise (beyond10x/ess#222).
- An event expectation may compare an identity field with a captured instance
  (beyond10x/ess#273).
- Suites declare `scenario_initial_state: empty` and run from an empty logical namespace
  (beyond10x/ess#312).
- Generated Rust and Go behaviours cover commands guarded by `when_related`
  (beyond10x/ess#319).
- `ess ui check` checks that a page actor is granted the commands it binds (beyond10x/ess#284);
  live updates reach nested composites and header titles (beyond10x/ess#354); a choice names its
  value and label fields and options may name a model enum (beyond10x/ess#328,
  beyond10x/ess#330).
- OpenAPI answers a `returns: true` outcome with 200 and its response, and a synchronous read
  outcome with 200 (beyond10x/ess#423, beyond10x/ess#424).
- Entity Runtime lowering publishes its lowerable subset and accumulates every refusal; each new
  `ess/22` construct is refused by name where entity-core has no equivalent (beyond10x/ess#231).

### Changed

- Generated behaviour contexts expose fallible companion methods, so an unavailable context
  answer refuses execution before storage or event effects. Existing context implementations keep
  their original methods; generated memory contexts implement the fallible seam.
- The `/ess/` site uses the shared docs-system product-site template, like the other product
  sites. Its landing page is `website/product.json`; its terminal sessions and the billing domain
  graph are recorded from the real `ess` binary by `cargo xtask site-data`, which
  `projection-check` holds to a fresh recording. The browser lab is gone: `/ess/lab` redirects to
  `/ess/docs/visualise`, and `task site-lab` is replaced by `task web-check`, which still builds
  the synthesized billing browser realization for WebAssembly and drives its boundary.
- The billing example's `IssueInvoice` takes the issuing instant, `issued_at: Timestamp`, and its
  `issued` outcome records it. `OutstandingInvoices` ranks by `issued_at desc`, which no outcome
  set before, so its order was the implementation's and the authored
  `outstanding-invoices-rank-latest-first` scenario could not be decided. The model still reads no
  clock: the caller states the instant. The committed suite, projections, synthesized trees and
  site data are regenerated, and the visualise page now shows that scenario as met.
- A declared order over RFC 3339 instants is checked by instant, not by text: the Rust runner and
  the emitted Go and TypeScript runtimes rank two texts that each name an instant by that instant,
  so `2026-01-05T10:00:01+02:00` ranks before `2026-01-05T09:00:03Z`. The reference target and the
  billing realization sort `issued_at` the same way. A second authored billing scenario,
  `outstanding-invoices-rank-by-instant`, issues the later instant first and spells the earlier
  one with an offset, so a target that ranks by issue order or by text now fails the suite.

### Fixed

- `check-history` no longer finds every history uncheckable when a model generates a
  `Timestamp` (beyond10x/ess#292).
- Rust synthesis accepts EKR wire labels and recursive Optional value types, and refuses Go names
  that are not identifiers (beyond10x/ess#400).
- The Rust external decision port binds authorization to the actual command input, and a Go
  component handler parameter no longer shadows an input domain package (beyond10x/ess#412,
  beyond10x/ess#414).
- Served Rust synthesis allocates collision-free codec names for distinct canonical commands
  (beyond10x/ess#415).
- Finite recursive typed input fixtures are admitted (beyond10x/ess#416).
- A witness arrangement is refused only where its branch reaches other rows
  (beyond10x/ess#287).
- The custom-runner contract for unpublished events is stated, so `expect_not_granted` can be
  checked (beyond10x/ess#347).

## [0.52.0] — 2026-10-03

### Added

- `ess-transport/1` binds events from an exact specification to broker, subject, envelope,
  delivery and stream declarations, compiling to `ess-transport-ir/1`. Transport validation
  refuses missing or ambiguous JetStream coverage; AsyncAPI generation uses the declared
  bindings (beyond10x/ess#390, beyond10x/ess#392).
- `ess generate client` emits typed Rust and Go event publishers with batching, flush/close
  operations, transport seams and optional NATS JetStream adapters. `ess-client-report/1`
  records generated operations and application obligations. At-least-once delivery remains
  explicitly unsupported (beyond10x/ess#395).
- Integer field bounds declared by supported invariants are projected into JSON Schema.
  Model-based Go and Rust type generation selects native integer widths for complete ranges;
  incomplete ranges retain exact-number types. Integer newtypes carry their own bounds and
  constants in schemas and generated native types (beyond10x/ess#394).
- Rust synthesis represents a struct's direct optional self-reference through deterministic
  boxed references, shared by declarations, constructors, accessors and wire codecs. Both Rust
  layouts and the shared Web codec support it; unsupported recursive layouts still refuse.
  Existing acyclic generated artifacts and serialized names remain unchanged
  (beyond10x/ess#400).
- `ess generate types --root` accepts an event and selects its payload plus referenced types.
  `--all-events` selects all event payloads and can be combined with `--all-types`
  (beyond10x/ess#393).

- `ess-ui/1` reads accept `filter:` for bounded listing and choice rows, with matching React
  and terminal semantics after live effects and before local paging. Filters never reach the
  server, share raw requests, and are not authorization. Seven `filter_*` checks reject invalid
  expressions, scopes, placements and server paging, and warn about parameter and export
  alternatives. Dynamic menu filters now follow the same fail-closed semantics in both renderers
  (beyond10x/ess#365). Older readers refuse the new read key.

### Changed

- **Breaking for generated model data libraries**: timestamps use Go `time.Time` and Rust
  `EssTimestamp(time::OffsetDateTime)` with RFC 3339 wire values and native spelling
  normalization. Anonymous shapes use positional names with a deterministic collision fallback;
  integer-constant newtypes expose constants and default constructors. `ess generate types`
  and `ess generate client` accept `--names short`, refusing ambiguous short names. Imported
  schema bundle output is unchanged (beyond10x/ess#406, beyond10x/ess#407,
  beyond10x/ess#408, beyond10x/ess#409).
- Release CI prepares verified artifacts with read-only permissions; the organization bot
  publishes the verified release from the trusted delivery environment.

- **Breaking for generated model data libraries with bounded integers**: top-level integer
  invariants publish JSON Schema bounds, and Rust/Go libraries use signed 32- or 64-bit fields
  when both bounds fit that width. One-sided and unbounded integers retain their exact-number
  representation; imported schema bundles are unchanged. Bounds and constants remain explicit
  runtime validation obligations (beyond10x/ess#394).

- **Breaking for a realization of a view with parameters, and for hand-written server code**:
  synthesized Go and Rust servers decode a view's declared parameters from the query string by
  wire name and pass them, typed, to the view port, whose method now takes them. A missing
  required or undecodable value is a `400` refusal; undeclared keys are ignored; queries for views
  with parameters stay obligations. The generated Rust `http::Request` has a new public field
  `query: String` and derives `Default`, so a hand-written `Request { … }` literal sets `query` or
  ends with `..Default::default()`. Two parameters of one view that spell one identifier in a
  target are refused, and a served view with a non-scalar parameter is refused (beyond10x/ess#311).
- Served surfaces agree on what they refuse and in which words: Decimal, Uuid and Bytes values
  and map keys admit exactly the published pattern in Go and Rust, and both answer `431` past
  the request-head size or 100 headers. The Rust server no longer exits when a caller hangs up
  early, and drops a connection silent for 1 s.

- **Breaking for a Go realization**: `ess generate synthesize --target go` generates every command
  behaviour and view query the plan marks generated, at parity with the Rust target, in a new
  package `types/behaviour`: `<Entity>Storage` (`Get`, `Put`, `Delete`, `List` in a stable
  order), `Context`, `Ports` (one field per storage port) and `New(ports) *Generated`, evaluated in
  Rust's order, existence selection included. Entities check their invariants
  (`BrokenInvariant()`). `<ctx>.Unimplemented` now covers owed seams only, so code that passed it
  as the whole behaviour bundle no longer compiles; pass `behaviour.New(ports)` and implement the
  owed seams. Package names `behaviour` and `invariant` are reserved, and a domain named like a
  standard-library package a generated file imports gets a renamed package. A store and a server
  entry point are not generated yet (beyond10x/ess#314).
- The gatepass example's `AdmitVisitor` stores the printed badge (`sets: {badge: input.badge}`).

### Fixed

- Recovery process diagnostics retain the observed Unix termination signal separately from
  timeout and exit status. Failure assertions print the complete outcome without guessing
  which actor sent a signal; non-Unix platforms report no signal.
- Contradictory integer equality invariants stay unsatisfiable in generated JSON Schema
  for required fields and integer newtypes, independent of declaration order. Optional
  fields retain their existing null and absence semantics.
- Synthesized server creation identities and Web/Clap existence handling agree with the
  declared command behavior; generated contract guidance describes the actual seams.
- Conformance synthesis handles the corrected optional inputs, copied-field guards,
  Boolean outcomes, bindings and response expectations from the consumer defect batch.
- Browser runner startup reports failures, isolates concurrent invocations and cleans up its
  process resources consistently.
- Generated Rust documentation prefixes every line and escapes standalone carriage returns,
  so compiler-admitted multiline descriptions produce compilable source. Successful LF and
  CRLF output stays byte-identical; source text and wire semantics are unchanged
  (beyond10x/ess#400).

## [0.51.0] — 2026-10-01

### Added

- `ess_ui::binding`: the route table between an `ess-ui/1` document and the HTTP surface ESS
  synthesizes, built by `ess_ui_check::binding(document, sources)` from `ess_gen::http::routes`
  for what the document names. It refuses by node path a name no network component serves, a
  non-scalar view parameter, a paged view, and state held in `server` or `server_session`.
  `ess_ui::binding::classify(status, body)` reads a served command's answer (Accepted, Refused,
  NotGranted, Malformed, Unfinished, Transport); its cases are recorded from the gatepass Rust and
  Go servers in `crates/ui/ess-ui/tests/vectors/answers.json`. `ess ui check --model` reports
  `read_params`: a read binding a parameter the view does not declare, and a required parameter
  left unbound (beyond10x/ess#311).
- `ess generate ui --target react --model <spec>`: the generated React app reads and commands the
  synthesized server through the binding. It emits `src/binding.ts` and a binding-driven
  `httpAdapter`; the base URL per component comes from
  `<meta name="ess-base-url:<component>">` (same origin when absent) and `setAuthorization`
  sets the caller. Command answers go through `runtime/answer.ts`, a port of `classify` held to
  the same vectors. A refusal shows on the form, confirm, action or account-menu entry that sent
  it and keeps the draft. A bound app plays no fixture channel: live sections poll at `refresh:`
  (5 s by default; outside 1 s to 24 h is refused). Without `--model` the project is unchanged.
  `ess ui check --model` also binds a shell region's `does:` (beyond10x/ess#311).
- `ess ui run --tui --path <doc> --model <spec> --base-url <url>`: the terminal renderer reads
  and commands a synthesized server over HTTP/1.1 (`http://` only; `https://` is refused by name).
  With more than one served component, `--base-url <component>=<url>` is repeated; the caller
  comes only from `ESS_UI_AUTHORIZATION`. Answers go through `ess_ui::binding::classify`; a
  refusal shows on the open form, the confirm or beside the action row and keeps the draft, and a
  command answered committed is never sent again. A bound run plays no fixture channel and polls
  live sections at `refresh:`. `DataAdapter::run` returns `ess_ui::binding::Answer`
  (beyond10x/ess#311).
- `ess generate ui --target tui --path <doc> --model <spec> --out <dir>` emits a Rust terminal
  app crate: `Cargo.toml`, `src/main.rs` (clap), `src/binding.rs` and `src/ui.yaml`, depending on
  `ess-ui-tui` at the generating release's tag, so generate with a released `ess`. The app takes
  `--base-url`, `ESS_UI_AUTHORIZATION`, and `--screen-once <WxH>`, which prints one frame without
  a terminal and exits 3 when a read on the page failed. Generation refuses to overwrite files it
  did not write, and writes nothing when it refuses (beyond10x/ess#311).
- `ess-ui/1`, additive: style tokens and themes (`docs/design/ui-style-tokens.md`). A document
  may write `tokens:` (`color`, `space`, `radius`, `type`, `tone`), merged over a built-in table
  equal to today's React stylesheet; `themes:`, each the tokens it overrides; `theme:`
  (`default`, `chosen_by: shell.<name>`); and `tone_maps:`, named by `tone_by.tones` beside
  `tone_by.map` on a badge and by the new `tone_by` on an icon. The loader resolves `tones` to
  its map, and a widget parameter carrying a map name is typed `{ref: tone_map}`.
  `ess_ui::Document::base_tokens` and `theme_tokens` return a theme's full table. `ess ui check`
  adds `token_values`, `token_names`, `token_refs`, `theme_tokens`, `theme_choice`,
  `tone_map_refs` and `tone_map_unused`. A reader older than this release refuses a document
  using any of these keys rather than ignoring them. No renderer reads tokens yet.

### Changed

- **Breaking for a generated React project**: `ess generate ui --target react` emits a plain React
  project. Its only runtime dependencies are `react` and `react-dom`; `react-router`, Vite and
  `@vitejs/plugin-react` are gone. Routing is a generated `runtime/router.tsx` over the History API
  (`Link`, `Redirect`, `Outlet`, `useLocation`, `useNavigate`, `useSearchParams` with
  react-router's signatures), and `routes.ts` gains `matchPage`. `dev`, `build` and `preview` run
  esbuild 0.28 (`tsc --noEmit` stays the checker), serve on `127.0.0.1` and keep serving without
  stdin; `index.html` moves to `www/`. Aliases written as paths and aliases with encoded segments
  route as before, and the image primitive type-checks against `@types/react` 19.3
  (beyond10x/ess#315).
- **Breaking for a Rust realization that implemented such a command's `…Behavior` obligation**:
  generated Rust servers select an `existing_instance:` refusal beside a creation, and a creating
  `unknown_instance:` branch beside an update, by looking the input identity up in the storage
  port before dispatch. `Generated<P>` now runs that command's behaviour and no longer forwards it
  to `P`. A command whose lookup would not match its creations stays an obligation. Go, Web and
  Clap still refuse both forms by name (beyond10x/ess#310).

### Fixed

- Generated output committed with its `.ess-output` regenerates in another checkout (a clone, a
  second worktree, CI, any umask) when its owned files still have their recorded bytes. A
  regeneration that changes nothing leaves `state.json` byte-identical, and the first one that
  writes records the new root. A state carried without matching files refuses, lists them, and
  prints the steps to re-enroll with `ess generate output adopt`. A root replaced by a copy
  mid-transaction refuses recovery there (beyond10x/ess#306).
- Synthesis is no longer slowed by commands that read the caller: each such command cost two whole
  syntheses, and now costs one focused run; witness searches are answered once per model. One
  downstream specification goes from 151 s to 6 s with byte-identical suites (beyond10x/ess#301).
- An entity whose identity type has one value (a one-variant enum, or a newtype whose invariants
  admit one value) synthesizes as a singleton: existence scenarios use the one row, a second
  create is witnessed as `existing_instance`, decoys are left out, rows that reference it share it,
  and a command acting on it is sent by a second caller (beyond10x/ess#287).
- Synthesis no longer sends an optional input a boundary row leaves out, so a scenario can no
  longer require an accepting branch for an input that an enum-and-presence refusal claims; a step
  whose input an earlier branch takes is withdrawn and refused as ESS-SYNTH-019
  (beyond10x/ess#280).
- A suite is admitted with every number it was written with: a value just below 2^53 (an
  invariant bound such as 9007199254740991) was read back one lower, so the scenario at that bound
  failed a correct target (beyond10x/ess#251).
- Inside nested quantifiers, a binder on the right of a comparison is the binder, not a text
  literal; a quoted or shorthand word naming a binder is refused (beyond10x/ess#289).
- `ess-cli/1` callables may declare `invalid_input: <code>`, naming one of their declared errors:
  a typed shape failure, or an unparsable, empty or rejected dynamic payload, then answers that
  code with `{}` data and exit 2. A dynamic payload repeating a key is refused before the
  validator runs (beyond10x/ess#274).

## [0.50.0] — 2026-10-01

### Fixed

- Synthesis: an aggregate view whose creating command has a `when_related` guard is witnessed
  instead of refused with ESS-SYNTH-017. Each row's related row is arranged, shared by rows given
  one value of the guard's input; every input a guard predicate compares with that row's owner
  link names an arranged owner; and a group key read from a related row's owner link holds one
  owner per value (beyond10x/ess#272).

## [0.49.0] — 2026-10-01

### Added

- `ess/20`: a `when_related` predicate may read the related row's held lifecycle state as
  `state`; older formats refuse it with `unsupported_format_version` naming `ess/20`. From
  `ess/20`, synthesis arranges a related row of an entity already being arranged one level deep,
  in its initial state; suites for earlier formats are unchanged (beyond10x/ess#229).

### Changed

- **Breaking for a caller of a generated server in a specification that declares actors**: served
  surfaces enforce actor grants. The generated server's `dispatch` and `handle` (Rust) and
  `dispatch` (Go) take the caller your realization authenticated the request as, and `serve` /
  `Serve<Component>` take an `authenticate` function that returns it. `admit` (Rust) and `Admit`
  (Go) expose the check. Before a command runs, a request with no caller, or with an actor the
  specification does not grant the command, gets `403 {"refused": "not granted", "actor": <name
  or null>}`. A command no actor is granted is refused to every caller; views are not
  grant-checked. The OpenAPI contract of a served component declares this refusal on every
  command. For served components the synthesized suite adds `<command>/grant/denied`, which
  borrows a scenario whose send the command accepts and requires that the target's event log
  grows by nothing, and `<command>/grant/admitted/<actor>` where a granted actor would otherwise
  never send its command (suite/26). A specification that serves nothing gets a note that
  enforcement is the caller's. Authored scenarios can expect the refusal with `refused:
  not_granted` (ess-scenario/4). New codes: ESS-AUTHOR-038 and 039, and ESS-AUTHOR-040 for an act
  sending a served command no actor is granted. How a request proves its actor remains the
  realization's job (beyond10x/ess#265).

### Fixed

- Synthesis: a scenario sending a command that reads the caller now also runs with the callers
  swapped and a fresh caller-supplied identity. That identity is replaced in every copy the model
  makes of it, including converted ones, and is always drawn inside the guards that read it. A
  run with no fresh identity left is named in a note, and a guard that leaves no fresh identity
  refuses the scenario (beyond10x/ess#275).
- Synthesis: a command that copies a value from a related row (`{related: …}` in `sets:` or
  `payload:`) through the same input its `when_related` guard reads now gets its success
  scenario. One row the guard also accepts is created before it and another after it, under the
  same owner where the row has one, so a target copying from the first, last, least or greatest
  accepted row fails. Where no such row can be arranged, `Note::UnaccompaniedRelatedCopy` says so.
  Previously the branch was refused with ESS-SYNTH-008 (beyond10x/ess#270).
- Synthesis: a branch with a `when:` beside a `when_subject:`, declared before a sibling with the
  same `when:`, gets its outcome, transition and wrong-state scenarios; the first declared of
  several selected branches answers. A refused wrong-state witness no longer states `c and none
  of: c, …` for a sibling admitting the same inputs, however it is spelled: it names the one
  sibling taking those inputs first, or the row the witness needed (beyond10x/ess#278).
- Synthesis: an aggregate view grouped by a key the creating command copies from a related row
  (`{related: …}` in `sets:`) gets its `<view>/aggregate` scenario: each row first creates the
  related row holding the key it wants, so a target aggregating under the wrong key or ignoring
  the owner link fails. ESS-SYNTH-017 says "does not set" only of a key nothing sets
  (beyond10x/ess#257).
- Synthesis: a `when_related` guard over the `via` field of an `owns` relation is witnessed on
  both sides, with a row of another owner for the refusal and one of the input's owner for
  success, instead of being refused with ESS-SYNTH-003 (beyond10x/ess#271).
- `ess verify diff`: a declaration added or removed on one side, in any of the nine families,
  leaves no residual and yields only its `<family>/<name>/added|removed` change, not
  `unclassified-changed`. An `attributes` edit on an actor present on both sides is still
  `unclassified-changed` (beyond10x/ess#276).

## [0.48.0] — 2026-09-30

### Added

- `ess ui test --path <document> <tests…> [--format text|json] [--playwright <out>]` runs
  `ess-ui-test/1` files: tests that open pages, select nodes by canonical node path (row key for
  collection items), type, choose, act, page, expect text, rows and section state, play live
  events, advance time and expect commands, with per-test fixtures. They run headless against
  the terminal renderer and write `ess-ui-test-report/1` (exit 1 on a failure); `--playwright`
  writes a Playwright spec for the generated React project from the same file, selecting
  `[data-ui-path]`, where every step the terminal refuses is `test.fixme` with the same reason.
  `ess-ui-tui` gains a read-only `App::regions()`; generated React column headers carry their
  column's `data-ui-path`. Example tests: `examples/partner-portal/tests/`.
- `ess verify conform report --suite <suite.json> --results <results.json> --implementation <name>
  --report-out <path> [--runner <name>@<version>]` writes an `ess-conformance-report/2` from the
  per-scenario results of a runner outside ESS, in any language. ESS admits the suite (an original
  suite of any admitted format, or an `ess-conformance-input/1` carrier) and takes coverage, the suite
  reference and policy from that admission, so the report qualifies exactly as one from ESS's own
  run would, including a suite that nests as deep as `conform run --suite` admits. Exit 0 when
  written, 2 when refused.
- `ess-conformance-results/1` (unreleased) is the results document: closed `format`, exact u64
  `completed_at`, optional `suite_digest` and `results: [{scenario_id, status, message?}]`, where
  `status` is `passed`, `failed`, `error` or `unsupported`. The command refuses the whole document,
  naming every offending entry, for a result for a scenario outside the suite, a scenario with no
  result, two results for one scenario, any other status, and a `suite_digest` that is not the
  admitted suite's. An entry refused for its own structure (an unknown field, say) still counts as
  the result for the scenario it names, so that scenario is not also reported as having none.
  Nothing is written on a refusal. `message` is read and not carried into the report.
- report/2 `producer_profile` gains `external-scenario-status/1`, or
  `external-scenario-status/1;runner=<name>@<version>`, for supplied results. It follows the Rust
  category rules (`skipped` unavailable) and says that ESS executed nothing. ESS's own report/2
  reader admits it; a reader that admits only `rust-scenario-status/1` and `go-scenario-status/1`
  refuses it. `aep plan artifact evidence --from` admits it from aep 0.66.0; aep 0.65.0 and earlier refuse it.
- `ess generate release check-conformance`, `publish-conformance` and `publish` still qualify a
  passed report with this profile, and say so: `conformance: passed (results supplied by
  <name>@<version>; ESS executed nothing) for the supplied exact declared selection`, or `by an
  external runner` when the report names none.
- Library: `ess_conformance::results` (`report`, `admit_suite`, `ExternalResults`, `Runner`,
  `RESULTS_FORMAT`) and `CountReport::from_external`. `ProducerProfile` gains `External`.
  `CountReport::producer_profile()` and `CountReport::runner()` tell supplied results from an ESS
  run.

### Changed

- A served `501` says whether the command's effect was committed, in a boolean `committed` member
  every `501` body now carries (beyond10x/ess#260). An unmet obligation, where nothing was written,
  answers `{"refused": …, "committed": false}`; a committed command whose delivery to a binding
  failed answers `{"refused": "delivering what the command published: …", "committed": true}`,
  with the same words as before. The contract's `501` schema declares `committed` (boolean,
  required) for every command. The generated Rust and Go servers answer the same members, and a
  served view's `501` carries `committed: false`.
- **Breaking for a Rust shell that matches every variant of the server's `entry::Refused`
  without a wildcard arm**: the committed case is a new variant, `Refused::Undelivered(String)`,
  where 0.47.0 answered `Refused::Unmet`. Add an `Undelivered` arm. A shell that matched
  `Refused::Unmet(detail)` and tested `detail` for the prefix `delivering what the command
  published` no longer sees that case under `Unmet`; match `Refused::Undelivered`, or call
  `Refused::committed()`. A shell that only calls `status()` or `to_string()` is unaffected: both
  answer as before. `http::Response::from(&Refused)` renders a refusal as served, `committed`
  included.
- The web bridge's `unmet-obligation` refusal carries `committed` the same way, and a command
  whose delivery failed after it took effect is the new `BridgeError::Undelivered` (the same
  `kind`); a `match` over every `BridgeError` variant without a wildcard arm needs one more arm.
- A newer `ess` delegating to the release an `ess-inputs.yaml` pins (`requires: ess X.Y.Z`) now
  prints its one-line `note: ess … is the dispatcher; delegating to ess …` on stderr for every
  command, not only `--version`, so output written by the pinned release is not taken for the
  newer one's (beyond10x/ess#261). `ESS_TOOLCHAIN_QUIET=1` silences it; stdout is the delegated
  release's alone.

### Fixed

- `ess ui check --model <dir>` reads the specification through the directory's
  `ess-inputs.yaml`, as `ess specify validate --path <dir>` does, instead of every YAML file
  below it; `--model <dir>/ess-inputs.yaml` means its directory (beyond10x/ess#262).

## [0.47.0] — 2026-09-30

### Added

- `ess-ui/1`: a renderer-neutral UI document format (`schemas/ui/ess-ui.schema.yaml`) with
  shells, pages, sections, composites, primitives, widgets, reads, commands, live channels and
  state placement per node. `ess ui load` loads a document, `ess ui check` reports findings by
  canonical node path (`ess-ui-check/1`, with `--model` against an ESS specification),
  `ess ui docs` renders the format reference from its schema, `ess ui run --tui` runs a document
  in the terminal against its fixtures, and `ess generate ui --target react` writes a Vite +
  React + TypeScript project. Example: `examples/partner-portal/`.
- The system crate's `SystemEvent` has `name() -> &'static str`: the qualified name the
  specification declares each variant's event under. Generated for every variant, including
  events a generated binding delivery reacts to or escalates into.
- Where a component is `reached_by: network`, the server's `wire` module has
  `encode_system_event(&SystemEvent) -> String`, covering every `SystemEvent` variant and writing
  `{"event": "<qualified name>", "payload": {…}}` — the same envelope a command's answer lists a
  published event in. In `--layout crate` it is `server::wire::encode_system_event`, behind the
  `server` feature. A runner names and encodes what the system's log carries without keeping an
  event table of its own.
- `System::take_published() -> Vec<SystemEvent>` (Rust) and `System.TakePublished()` (Go) take
  every event the pump has already delivered off the log. A pump returns with every logged event
  delivered — a binding whose attempt stopped holds the event in its own held-back list, not on
  the log — and events published since the last pump stay for the next one. Where a binding's
  delivery is generated, `take_invocations()` / `TakeInvocations()`
  take the record of what the bindings invoked. A shell that pumps itself calls them to keep a
  long-running process bounded.
- `server::http::Request` has `headers: Vec<(String, String)>`: every request header in arrival
  order, the name lower-cased and the value trimmed, a repeated name kept twice. Routing does not
  read them; a shell reads `authorization` there to authenticate the caller before `dispatch`.
  `http::read` keeps at most `http::MAX_HEADERS` (100) headers and answers `431` beyond that.
- The Go target's server package has an `encodeEvent…` encoder for every generated event.

### Changed

- Every surface that answers a command now answers with `published`: every event the outcome
  published, in publication order, each `{"event": "<qualified name>", "payload": {…}}`. That is
  the Rust HTTP surface, each surface's transport-free `handle`, and the Go HTTP surface; the web
  bridge's `run` already listed them in that shape. The created identity of a creating command is
  in its event's payload. An outcome that publishes nothing answers `"published": []`. The other
  members (`outcome`, `error`, `payload`) are unchanged. Before this the Rust and Go servers'
  answers never carried the events; only the component-level `wire::encode_outcome_*` listed them.
- The OpenAPI projection declares it. Every command response schema requires `published`: one
  `prefixItems` entry per event the branch emits, in emit order, each `{event: <const qualified
  name>, payload: {$ref: <Event>.Event}}`, with `items: false`, so the same events in another
  order or one of them twice is not the branch's answer; a branch that emits nothing has at most
  zero items. Each emitted event's payload schema is added to `components.schemas` as
  `<qualified name>.Event`. The wording "published to consumers rather than returned here" is
  replaced: the events are published to consumers and listed under `published`.
- **`501` now has two meanings, and the contract declares it.** Every command operation in the
  OpenAPI projection, and in the contract a generated server serves, gains a `501` response
  (`{"refused": <text>}`): the realization is unfinished. Either a port the command runs reported
  an unmet obligation — as before — or, new, the command's effect was committed and delivering what
  *this* command published to a binding failed; then `refused` begins `delivering what the command
  published`, and each binding whose delivery failed keeps its event and is attempted again on a
  later pump, while no other binding receives it twice. An event an earlier command left
  undelivered never makes a later command's answer `501`. A client must not retry a `501`:
  after a failed delivery a retry performs the command a second time. The Rust and Go servers,
  and `handle`'s `entry::Refused::Unmet`, answer it the same way. The response-status set of every
  command grows by `501`, so a client generated from an earlier document sees a new status.
- **This is a wire change for existing clients.** Every command answer gains a required member,
  also for models whose commands publish nothing. A client that reads members by name is
  unaffected. A client generated from or validating against an earlier OpenAPI document, whose
  response schemas are `additionalProperties: false`, rejects the new answers until it is
  regenerated from the new document.
- The served dispatch — the HTTP route and `handle`, Rust and Go — pumps after every command, so
  every binding reacting to what it published is delivered before the answer, and then takes the
  delivered events and the binding record off the system. A long-running generated server no
  longer grows its log, its binding record or a component's outbox with every request. An
  in-process caller that read `System::published()` after `dispatch` or `handle` now finds it
  empty: the command's events are in the answer, and events a binding's command published in turn
  were delivered and taken. The log is taken whatever the pump answered. When delivering this
  command's events fails the command's effect stands and the answer is the unmet obligation
  (`501`, `entry::Refused::Unmet`); the binding that failed holds the event for a later pump.
- The served functions (`serve`, `dispatch`, `handle`) are bounded by what `System::pump` needs —
  each component's behaviours by its own port, and the system's obligations where it has any —
  instead of every component's behaviours by the served component's port.
- **Breaking for a caller that builds a `Request`: `server::http::Request` gains the public
  field `headers: Vec<(String, String)>`.** A shell that builds a `Request` with a struct literal
  (to call `dispatch` without a socket) no longer compiles until it supplies `headers` (for
  example `headers: Vec::new()`). A shell that only receives `Request`s from `http::read` is
  unaffected.
- A command whose contract requires no body — one with no input, or whose every input field is
  optional — is answered for a `POST` with no body or an empty (whitespace-only) body, as its
  input `{}`, by the Rust and the Go server alike. Before, such a request was refused `400` "the
  body is not JSON" although the contract declares no required `requestBody`. The document and
  the servers read that fact from one function, `ess_gen::http::body_required`.
- The generated Go server answers one request at a time against the system: the served dispatch
  holds one package-level lock from reading the input through the port call, `Pump` and
  `TakePublished`. `net/http` serves each connection on its own goroutine, and concurrent commands
  on one shared log could livelock `Pump` or race the realization's state. Requests still read
  their bodies concurrently.
- The pump — Rust `System::pump`, Go `System.Pump` — tracks delivery per binding, with a
  held-back list per binding. Every binding reacting to an event gets one attempt at it, and the
  pump passes the event once each has had its attempt, so an event that keeps failing no longer
  blocks every event after it. A binding whose attempt an unmet obligation stopped holds the event
  in its own held-back list when it declares `at_least_once`; so does a declared refusal its
  `on_failure: retry` answers, which before held the event for every binding. Each pump attempts
  the held events again for their own binding alone, after the events published since; one that
  fails again stays held and does not fail the pump. `pump`'s `Err` / `Pump`'s result is the first
  failure among the events it delivered for the first time — what was published since the last
  pump and what delivering that published — so a served answer is `501` only when delivering its
  own command's events failed. Before, an unmet obligation stopped the whole pump at the event:
  every later pump stopped there again, every later served command was answered `501`, and the
  bindings beside the failing one either lost the event or were delivered it again.
- The pump never delivers an occurrence again to a binding that already ran. An `at_most_once`
  binding runs once per occurrence: its stopped attempt is reported and not repeated, unless its
  own `on_failure: retry` puts the attempt back, and `redeliver` / `Redeliver` — which runs every
  `at_least_once` binding again — leaves it out. A failed selection ends that binding's attempt,
  not the event's: the other reacting bindings still run, and it is not held back, because its
  policy was applied.
- The web bridge runs the same Rust pump after every command, so it too keeps answering after an
  event that keeps failing: the command whose event stuck is refused `unmet-obligation`, and
  every command after it comes back with its own outcome.
- Regenerated: `generated/openapi/invoice-service.yaml`, `generated/openapi/email-service.yaml`;
  `generated/rust/gatepass` (`gatepass-server`: `entry.rs`, `http.rs`, `pass_service.rs`,
  `wire.rs`, `pass-service.openapi.json`; `gatepass-system/src/lib.rs`); `generated/rust/billing`
  (`billing-system/src/lib.rs`); `generated/go/gatepass` (`server/passservice.go`,
  `server/server.go`, `server/wire.go`, `server/pass-service.openapi.json`, `system/system.go`);
  `generated/go/billing` (`system/system.go`).

### Fixed

- `ess verify diff` no longer reports `system/<system>/unclassified-changed` beside an added or
  regrouped aggregate view: `aggregation` is compared as `grouping-changed` and
  `field-aggregate-changed` and is no longer left in the residual (beyond10x/ess#256).
- `ess import openapi` reads a closed tuple (`prefixItems` with `items: false`, or `maxItems: 0`),
  so the contracts `ess generate` now writes, whose `published` list is one, import without
  refusals.

## [0.46.1] — 2026-09-30

### Fixed

- `ess verify diff` classifies an outcome's error payload sources (ess/19 `payload:` keyed by the
  error a refusal reports) instead of reporting one `system/<name>/unclassified-changed`
  (beyond10x/ess#253). Declaring sources on an outcome is
  `command/<command>/outcome-error-payload-added/<outcome>`, dropping them is
  `outcome-error-payload-removed` and replacing them is `outcome-error-payload-changed`: one change
  per outcome, each side one `<Error>.<field> <- <source>` line per determined field, related
  `changed` as the event payload's `outcome-payload-changed` is.
- `ess verify diff` also classifies an outcome's `accepts: nothing` (ess/15), `returns:` (ess/17)
  and caller-decided refusal (ess/16) moving, as `outcome-accepts-nothing-changed`,
  `outcome-returns-changed` and `outcome-decided-by-caller-changed`, `{outcome, before, after}`
  booleans related `changed` as `outcome-refuses-changed` is. Each fell to
  `unclassified-changed` before.
- The new kinds need `ess-diff/12` (released in 0.46.1; `ess-diff/11` shipped in 0.42.0); writers
  and readers of `/3` to `/11` refuse them with `unsupported_format_version`. A delta without one of
  them keeps its format and bytes. A test now fails when a compiled outcome writes a key the diff
  neither compares nor deliberately leaves to the residual.

## [0.46.0] — 2026-09-30

### Added

- `ess generate synthesize --target rust` generates the behaviour of every command whose outcomes
  the specification fully determines, instead of owing it as a `…Behavior` obligation. The types
  crate gains a `behaviour` module: one storage trait per entity the generated behaviours read or
  write (get, put and delete a snapshot by identity; ess generates the trait, never a store), a
  `Context` trait (the caller's attributes, the identities and values the model says the
  implementation assigns, and the answer to each `external:` branch, forced or decided), and
  `Generated<P>`, which implements every generated `…Behavior` trait over those ports and forwards
  every behaviour and query still owed to `P`, so it is a complete bundle for every component port.
  Evaluation follows the conformance interpreter and the precedence order of
  `docs/design/cross-record-and-stored-field-guards.md`; moves go through the generated typestate,
  and a write to an entity declaring `invariants:` is refused when `broken_invariant` names one.
- Generated: `when:`, `when_subject:` (both shapes), `when_subject_state:`, `unknown_instance:`,
  `wrong_state:`, defaults, `external:` with and without an input guard; `creates:`, `moves:`,
  `updates:`, `deletes:`; `sets:` from input, literals, `{increment:}`, `{cleared}`, the caller,
  `{subject:}` and `{generated: true}`; payloads from input, subject fields, the caller and
  generated values; a declared error's fields where the held row determines them (its state, or a
  stored field of the same name and type).
- The Rust target also generates the query of every view whose rows the specification fully
  determines: projections of the source entity's own fields and `state`, `filter:` views,
  `order_by:` views, and `aggregation:` views with `group_by`, `count`, `count_distinct`, `sum`,
  `min`, `max` and `avg`, including `skip_absent`. The plan marks each such `view_query` capability
  generated. The query sits on `behaviour::Generated` and reads through `list`, a new method on the
  entity's storage port, emitted only where a generated query reads that entity. A filter keeps a
  row only where it holds; a false or unknown filter drops it. Aggregations follow the conformance
  suite's semantics: an absent group key forms one group, a number is keyed by its value, `avg` is
  rounded half-even to six digits, and an ungrouped aggregation is one row even when empty.
- The plan names, for each command behaviour or view query still owed, the construct that keeps it
  an obligation (`ObligationReason::Undetermined`, "kept an obligation by …"). For a command:
  `when_related:`, `{related:}`, `when_subject_state:` beside `external:`, a subject predicate
  choosing between a move and an update, an unknown identity no branch answers, `instances:`,
  `affects:`, a typed response, a retained result, error fields no source determines, a creation
  leaving a required field undetermined. For a view: a parameter (`params:`), paging (`paging:`),
  ordering by an optional field or by a `Timestamp`, or a filter with a guard the generator does
  not decide.
- The Go target keeps a seam, owed and stubbed, for each command behaviour and view query the plan
  marks generated, and names that in `TARGET.md` as a weakening. The unlinked web bundle refuses a
  generated query as `query ports`.
- The Rust synthesis target generates each entity's invariant check. An entity that declares
  `invariants:` gets `impl <Entity>Data { pub fn broken_invariant(&self) -> Option<&'static str> }`,
  returning the first declared invariant the value breaks (its declared text) or `None`. Every
  predicate form an entity invariant admits is evaluated: comparisons (numbers by exact decimal
  value, `Timestamp` by instant, other text by bytes), `any_of`/`none_of`, the string and
  case-insensitive operators, text and collection `.count`, list positions, `defined`, truthiness,
  `all`/`any`/`not`, and `forall`/`exists` over lists and maps. Reads of something absent — an
  empty `Optional`, a list position past the end, or `state`, which the data type does not hold —
  are unknown and break nothing, as the conformance interpreter reads them. An invariant the target
  cannot evaluate is refused at synthesis naming it. The shared evaluator is appended to the types
  crate's `primitives` module only in models that declare an entity invariant; other models keep
  their bytes.
- `ess generate synthesize --target rust` puts the declared actor grants into the types crate as
  data. The new `actor` module has an `Actor` enum with one variant per declared actor,
  `Actor::ALL`, `Actor::name()` (the qualified name) and `may(actor) -> &'static [&'static str]`,
  which lists the qualified names of the commands the actor may invoke. Generated code still
  enforces no grant. Each plan's `actor grants` row now says the grant is generated as data and
  that the caller enforces it. The Go target's `TARGET.md` names the missing grant table as a
  weakening. A model without actors produces identical bytes.
- **The generated Rust server has a transport-free entry point.** Each served component's module
  now has `pub fn handle(system, name, input: json::Value) -> Result<json::Value, entry::Refused>`,
  which runs any command or view of that surface by its qualified name with no socket. It calls the
  same decode, port and render function as the HTTP route, so the outcome is the one the route's
  body renders, and the refusals are the route's own: input the declared schema refuses
  (`Refused::Input`, the route's `400`) and an unmet obligation (`Refused::Unmet`, the route's
  `501`). A name the surface does not declare is `Refused::Unknown`, which names it. The dispatcher
  behind `serve` is now public too, so a caller can pass it a request value it built itself.
- `ess generate synthesize --target rust --layout crate` writes one crate at `--out` instead of a
  workspace: `Cargo.toml` and `src/lib.rs` at the root, one module per bounded context, the
  component ports under `src/ports/`, the bindings in `src/system.rs`, and the HTTP surface (`http`,
  `wire`, `json`, `entry`, route modules) under `src/server/` behind a `server` Cargo feature that
  is off by default. Without the feature the crate has no `std::net`; with it, the crate passes the
  same synthesized conformance suite as the workspace layout. `plan.json` records the layout in its
  `scope`, and `PLAN.md` and every file header name `ess synthesize --layout crate`. A bounded
  context named `ports`, `system` or `server` becomes `<name>_domain` in this layout only. The
  default `--layout workspace` output is byte-identical to before; `--target go`, `web` and `clap`
  refuse `--layout crate` with exit status 2 and write nothing. The library exposes it as
  `ess_synth::synthesize_laid_out` with `OutputLayout`, `LayoutRefusal` and `SynthesisFailure`.
- Specification format `ess/19`: an outcome that reports an error may say where the error's fields
  come from, with a `payload:` block keyed by the error —
  `payload: {orders.TooMany: {requested: input.quantity, limit: 10}}`. Each field takes the sources
  an event payload takes (an input, a literal, `{subject: …}`, `{caller: …}`, `{generated: true}`)
  and is checked the same way: a field the error does not declare is refused as
  `undeclared_reference` and a source of another type as `type_mismatch`. `{subject: …}` reads the
  row the refusal is answered for (`wrong_state:`, a held-state or stored-field guard) and is
  refused on an input-guarded refusal and on `unknown_instance:`. An earlier header refuses the
  block by name with `unsupported_format_version`; a model without it keeps its bytes and compiled
  digest. The compiled model carries the resolved sources as `error_payload` on the outcome.
- The conformance interpreter carries the declared fields on the error it reports, and a
  synthesized suite's `expect_error` compares every declared field whose value the scenario
  determines. An error field with no declared source is carried as none, as before.
- `ess generate synthesize --target rust` generates the behaviour of a command whose every error
  field has a declared source (or is read from the held row, as before), filling each field from its
  source.
- The generated `PLAN.md` has a **Ports — yours to provide** section wherever the plan generates a
  command behaviour or a view query: one storage port per entity a generated behaviour or query
  reads or writes, and a context port for the caller's attributes, the values the implementation
  assigns and the `external:` branches. Synthesis generates each port's contract and never an
  implementation of one. A plan that generates neither keeps its bytes.
- The synthesis guide states the rule — what the specification fully determines is generated; what
  it cannot determine is an obligation — and lists the ports, the constructs that keep a command or
  a view query an obligation, and actor grants as generated data. The commands-and-outcomes guide
  documents `ess/19` `payload:` sources for an error's fields.

### Changed

- The committed billing plan is 48 capabilities: 40 generated, 4 obligations, 4 refused
  (`IssueInvoice`, `CancelInvoice` and `SendEmail` are generated); gatepass's is 29: 26 generated,
  1 obligation, 2 refused (`AdmitVisitor` and `SignOutVisitor` are generated). The committed trees
  under `generated/rust/billing` and `generated/rust/gatepass` are regenerated, including the new
  `entry.rs` in `generated/rust/gatepass/crates/gatepass-server/src/`.
- The generated Rust `Decimal` and the web target's notes no longer state that behaviour is never
  synthesised.

### Fixed

- A served command outcome whose declared error has no fields no longer gives the generated server
  crate an unused `error` binding, which failed a consumer's `-D warnings` build.

## [0.45.0] — 2026-09-29

### Added

- `ess generate synthesize --target go` represents `Json` as the generated `primitives.Json`, a
  wrapper over the document text, at every position the Go target types: newtypes, struct members
  (bare, `List`, `Map`, `Optional`), union variants, entity fields, command inputs and responses,
  events, errors, view rows and binding-copied fields. The served surface reads a `Json` value with
  its object members in the order they arrived and its numbers as spelled, and writes it back
  through `json.RawMessage`; a model without `Json` synthesizes the same Go bytes as before
  (beyond10x/ess#224).
- `ess generate synthesize --target web` represents `Json` at every position the web target types:
  newtypes, struct members (bare, `List`, `Map`, `Optional`), union variants, entity fields, command
  inputs, events, errors, view rows and binding-copied fields. The bridge crate re-exports the Rust
  types crate's `json::Value`, so the module carries a `Json` value unchanged (member order and
  number spelling kept). The page edits one as JSON text and holds it as `JSON.parse` answers it,
  typed `JsonValue` for `tsc --checkJs`; `TARGET.md` states the page's limit (numbers are doubles,
  integer-like member names first). A model without `Json` synthesizes the same web bytes as before
  (beyond10x/ess#224).
- `ess generate synthesize --target clap` accepts a model that uses `Json` (beyond10x/ess#224). The
  generated CLI carries the Rust types crate's `json` module byte for byte, and a `Json` flag (bare,
  optional, repeated or through a newtype) takes one argument holding a JSON document, read at parse
  time into `json::Value` with member order and number spelling kept; a malformed document is a
  usage error naming the byte it stopped at. A handler prints a `Json` response unchanged with
  `json::push_value`. A struct, union or map input holding `Json` stays one free-text flag, as for
  any member type. A model without `Json` synthesizes the same bytes.
- With `rust` representing `Json` since 0.44.0, no code target refuses a model for using `Json` any
  more.

## [0.44.0] — 2026-09-29

### Added

- `ess generate synthesize --target rust` represents `Json` as the generated types crate's
  dependency-free `json::Value` (beyond10x/ess#224). It covers newtypes, struct members (also in a
  list, a map or an `Optional`), union variants, entity fields, command inputs and responses, event
  and error payloads, view rows and binding mappings. The types crate carries the `json` module only
  when the model uses `Json`, and the server crate re-exports it. The wire codecs carry an object,
  array, number, string, boolean or null unchanged: members keep their order and numbers keep their
  spelling. `--target go`, `web` and `clap` still refuse `Json` and name the target. A model without
  `Json` synthesizes the same bytes as before.

### Changed

- The public documentation is reorganized for somebody adopting ESS. Start here pages cover
  install (macOS and Linux), a first specification, a first conformance run, one page per runner
  (TypeScript, Go, Rust) and use with an agent, and every command they show is run by
  `crates/edge/ess-cli/tests/tutorial_page.rs`. The two long guides are split into task pages, with
  the old pages kept as indexes so old links and anchors still land. The CLI reference's command
  sections are generated from the command definition (`cargo xtask cli-reference`), a new
  diagnostics page lists every code and refusal name with its repair (`cargo xtask diagnostics`), a
  what-changed page is generated from `changes/`, and `cargo xtask docs` now fails for any format
  family a page names that is not tracked, and for a README that installs an older release.

## [0.43.0] — 2026-09-29

### Fixed

- **An input-guarded refusal beside held-state branches** (beyond10x/ess#227, first filed as
  #213). A `when:` + `error:` branch naming no subject may now sit beside `when_subject_state:` and
  `when_state_changes:` branches, so "the new value is refused whatever the record's state" has a
  form on a command acting on an existing record. It was refused as ESS-COMMAND-003
  (`unobservable_fact`), and naming a subject on it is still `refusal_mutated_state`. No key is
  added, so no format gates it: it validates at every format that has `when_subject_state:`. It is
  answered before existence and before the held state (the #209 precedence): the joint state × input
  partition counts an input it claims as its alone in every state, and where the prover cannot
  decide its guard (`secret.count < 12`) the other branches are proved over every input on their
  own. Synthesis sends the refused input for an identity nothing stores, then on a record of its own
  arranged and observed in each lifecycle state, and at the overlap with each sibling that runs in
  that state and reads the input; each send requires the error, no event and the row unchanged. A
  target reading the held state, the record, or a state-guarded sibling before the input fails. The
  model interpreter answers an input-guarded refusal before anything else is read, so it decides a
  request such a refusal claims on a command whose other branches it does not interpret yet; Entity
  Runtime already decides it before the row is loaded. Of two input-guarded refusals one request selects, the first declared answers, as Entity Runtime orders them: validation admits the overlap (it was `conflicting_declaration` on a held-state command), the interpreter returns that one refusal, and synthesis has a refusal's witness refute only the refusals declared before it, so a refusal nested inside an earlier one keeps its scenario rather than being withdrawn. Where the prover cannot decide one refusal's guard, only that refusal leaves the joint proof; a decidable one beside it still counts. One precedence order now answers every command, written once in the cross-record guards design note and linked from the others: on a `when_related:` command `existing_instance:` then `exists: false`; then input-guarded refusals, first declared; then existence of the addressed row; then the held state; then accepting and external branches in declaration order. The interpreter answers a missing related row by its `exists: false` branch before an input refusal, and synthesis sends that branch an input a refusal claims, so a target checking the input first fails it. Committed suites are byte-identical.

- **The generated explorer decides a step in Entity Runtime's order (beyond10x/ess#235).** The
  seeded explorer in the Go and TypeScript conformance packages answered a command's `wrong_state`
  branch before evaluating any guard, so a target that refuses a bad input whatever state the
  subject is in — as Entity Runtime and synthesis do — was reported as disagreeing. The explorer now
  takes an input-guarded refusal (a `when:` with an `error:`) first, the first declared whose guard
  holds, before it reads the record, its state or an external branch; then the accepting guarded
  branch or the default; and answers `wrong_state` only where that branch moves from a state no
  move of the command starts from. A branch that moves nothing answers in every state, an eligible
  external branch included: on a subject resting where no move starts, the explorer offers it
  beside `wrong_state` and, once arranged, expects it. Two accepting guards that both hold still
  leave the draw ambiguous, unless every one of them moves from such a state.
  `docs/design/mutation-audit-and-model-runner.md` states the order.

- **Synthesis witnesses a stored-row predicate over an `Optional` field the creating command leaves
  absent (#239).** A `when_related: {via: …, predicate: {site: {exists: false}}}` branch, where the
  related row's creating command does not write the `Optional` `site` and a later command sets it,
  was refused `ESS-SYNTH-003` ("no candidate of the 2 tried … over the rows 2 bounded arrangements
  left"): the search offered the row as the creator leaves it, but read its unwritten `site` as
  undetermined, so neither `exists: false` nor `not defined(site)` held on any row. An arranged
  row now records the `Optional` fields no step since its creation wrote, and a predicate reads
  each as absent until a later `sets:` writes it. The branch is witnessed on the row the creator
  left, its sibling on a row the later command wrote, and a target reading the field as present
  fails. The same holds for `when_subject:` and for a `defined()` guard in either direction. A
  field some writer outside the row's own steps can reach — an `affects:` or `instances:` outcome
  on the entity, or an `updates:`/`moves:` of a command a binding invokes — is still read as
  undetermined, since a decoy's act or the target's own reaction may have written it. The
  observation before the command names the row's identity and state but does not require the
  absent field, since a view row may leave an absent field out. An `Optional` member of a struct
  field, left out through an omitted `Optional` input, is still refused `ESS-SYNTH-003` by name: a
  struct with an undetermined member is not determined as a whole. Committed suites regenerate
  byte-identical.

- **A guard over a stored `Map`'s entries is witnessed on both sides (#240).** A stored
  `redirect_uris: Map<String, String>` set from a map input held one entry on every arranged row,
  but conformance published no fact for a map's entries, so `exists`/`forall` over a map — on a
  command's input, on its subject (`when_subject`) or on a related row (`when_related`) — was
  undecided everywhere, and `{not: {exists: {in: redirect_uris, as: r, that: r ==
  input.application}}}` and its accepting default were both refused as `ESS-SYNTH-003`. A map now
  publishes its values at their positions in key order, which is what the quantifier binds: the
  compiler types `r` as the value type and Entity Runtime folds the values in canonical key order,
  and `predicates.md` now says so. A comparison between the bound element and an `input.` field
  inside a quantifier over a stored list or map is grounded on each element the arranged row holds,
  so the input is sent once equal to a value the row holds and once equal to none; a target that
  ignores the entries, reads the map's keys or reads only whether it is empty fails. The same
  guards over a stored `List` compared with an `input.` field were refused the same way and are now
  witnessed. The arranged row holds several entries where the collection is written from an input:
  where one element decides the quantifier — an `exists` that holds, a `forall` that fails — that
  element is neither the first nor the last in key order, and where the whole collection decides it
  the row holds two or more, so a target reading only the first value, only the last, or `forall` for
  `exists` (and the reverse) fails a scenario too. A `Timestamp` map value orders by its instant
  inside a quantifier, as a list element does. A model that quantifies over no map and compares no
  quantified element with its input keeps its suite bytes.

- An authored act that names an `external:` branch under `outcome:` now compiles into a
  `configure_external_outcome` for that branch immediately before its `execute_command`, as a
  synthesized scenario does, so a target is told which answer to give for that one call
  (beyond10x/ess#243). Before, the act compiled into a plain `execute_command` + `expect_outcome`
  that no target could satisfy deterministically. The branch name is the stated answer, so no new
  key and no new `ess-scenario` version are needed; acts naming a branch the input decides compile
  byte for byte as before.
- `ess verify conform author` (and `ess specify validate` with a `scenarios:` list) refuses an act
  with `ESS-AUTHOR-037` when one of its claims holds only on an `external:` answer it does not state,
  whether or not `outcome:` is written. Checked: its error, its direct response, each event it claims
  published and each it claims absent. Answers reached: those of the act's own command and of every
  command a binding invokes from what it publishes, transitively; a binding's escalation needs its
  invoked command to fail. The refusal names every such branch as `command/branch`. The one answer an
  act states is its own command's external branch under `outcome:`; there is no key for a binding's
  call, so a claim of an escalation such as `billing.email.DeliveryEscalated` on a `CreateInvoice` act
  is refused naming `billing.email.SendEmail/failed` and left to synthesis. An event another command
  publishes on an input-decided branch exempts a claim only when the act reaches that command.
  Coverage inventories (Rust, Go, TypeScript and the browser admission) accept `ESS-AUTHOR-037` as an
  authored refusal.

- **Synthesized inputs satisfy the invariants over their nested members, and guards over nested
  input paths are witnessed (beyond10x/ess#234).**
  - An entity invariant over the members of a struct input a branch copies into a stored field
    (`sets: {fingerprint: input.fingerprint}` beside `fingerprint.version == "canonical-v1"` or
    `fingerprint.origin == fingerprint.route`) is met by every input synthesis sends, so the
    scenarios creating or updating the entity no longer leave a row its own invariant refuses.
    Before, the members carried their placeholder witnesses and every such scenario failed
    against a correct target.
  - A struct type with invariants used as a command input is synthesizable. Before, every
    candidate was refused by the type (`ESS-SYNTH-003`, "no candidate of the 0 tried").
  - The witness solves its base for those invariants once, per instance: the leaves an invariant
    reads are tried at its literals, one either side, and at each other's value for a comparison
    of two members, and a list whose `.count` an invariant reads at the lengths it names. A further
    instance tries each numeric literal moved by its ordinal first, so it still differs from the
    first wherever an invariant bounds a member rather than pinning it (`start >= 5`). A base that
    already satisfies them keeps its bytes.
  - Every input is held to the entity invariants of the branches it can reach, not to all of them
    at once. Two branches copying one input into entities that disagree (`version == "v2"` and
    `version == "v1"`) each send an input their own entity accepts. A guard moving a member an
    invariant ties to another (`origin == "eu"` beside `origin == route`, `low > 10` beside
    `low < high`) moves the other with it. An input that still breaks one is never sent.
  - A branch whose entity invariants no bounded input meets (a strict chain over five members) is
    refused `ESS-SYNTH-003`, naming each invariant. Before, it was sent an input the entity
    refuses, and its scenarios failed against a correct target.
  - A `when:` equality between an input and a member of another input (`owner == ticket.owner`)
    is witnessed on both sides: each side is also tried at the other's value. Before, the
    accepting branch was refused `ESS-SYNTH-003`.
  - A wrong-state scenario whose sibling `when_subject` compares a stored field with a nested
    input path (`fence != input.publication.expected_fence`) sends an input equal to the value the
    arranged row holds. Before, it was refused `ESS-SYNTH-003` ("a row in this state refuting
    every one of: …").
  - An input-guarded refusal declared beside a `when_subject` over a member of a stored optional
    struct is witnessed on a row whose struct no arranging step determined: the refusal answers
    before the row is read.
  - A `when_subject` or `when_related` guard over a member of an `Optional` struct the row holds
    absent (`meta.tier == Gold` where the creator left `meta` unwritten, as in beyond10x/ess#239)
    is read as a target reads it: unknown, so not taken. The default and every other branch are
    witnessed on that row, a wrong-state scenario counts the guard as refuted there, and only the
    guard no row takes is refused with its `ESS-SYNTH-003`. Negated, the guard stays unknown and
    is not taken either. An `Optional` field whose only later writer generates it is arrangeable
    from the row its creator leaves it absent on. Before, every branch of the command was refused.

- **`{$instance: …}` inside a list, a map value or a struct member of an authored step**
  (beyond10x/ess#242). `ring_sequence: [{$instance: a}, {$instance: b}]` for a
  `List<ReleaseRingId>` input was refused as ESS-AUTHOR-015 "expected Uuid, found a mapping", so a
  command taking several identities could not be authored; inside a map value the reference was
  not checked at all and reached the target as the mapping `{"$instance": "a"}`. A reference is now
  admitted wherever the declared type at its position is the instance's identity type, at any
  depth, a union payload typed by the variant its tag names included, and resolves to the identity the run bound, as a whole-field one does. At a position of
  any other type it is refused as ESS-AUTHOR-022 naming the position (`labels[1]`, `pair.note`,
  `tags[owner]`, `target.value`); one that nothing can place, at an undeclared member or inside a
  value of the wrong shape, is refused naming it in every container, inside map values and unions
  too, where the shape check reads no member. Inside an event payload or an error it is refused
  as ESS-AUTHOR-021, as a whole-field one is. Such a value is written as the new scenario value kinds `list` (`items`) and `members`
  (`members`), whose elements are literals, instances or those kinds again, in suite
  `ess-conformance/32` (`/33` with coverage); each implies every major below it, older readers
  refuse the envelope, and a structured value holding no reference stays a `literal`, so every
  other suite keeps its format and bytes. The Rust runner and the model interpreter resolve it;
  Go and TypeScript generation refuse such a suite, naming the Rust runner; the browser player
  describes it element by element.

## [0.42.0] — 2026-09-29

### Changed

- `ess verify conform mutate` no longer scores as `survived` a mutant no scenario could kill
  (beyond10x/ess#218), on `--target` and `--emit`/`--collect` alike:
  - A guard mutant that leaves its outcome's guard satisfied by no input — `any: [x == A, x == B]`
    flipped to `all:` — is `equivalent` (`ESS-MUTATE-005`), and its entry names the guard as
    `unsatisfiable_guard`. The guard is decided only for equality, membership and truth tests of
    non-optional scalar input fields (not a `Timestamp`) against literals, with the baseline's
    guard at the same outcome satisfied, by trying every combination of each field's values that
    could matter — a boolean's two, an enum's variants, and for any other field its literals and
    one value none of them equals — where there are at most 64. The combinations are counted
    before any invariant applies, so a guard is never called dead that an input satisfies; an
    ordering, a text match, a quantifier, a comparison of two fields, or a guard with more
    combinations is not decided, and such a mutant is scored as before. A failing scenario still
    kills it, and a changed scenario nothing scored keeps it `inconclusive`; otherwise
    `equivalent` outranks `unwitnessed`, so the #203 shape (a flipped connective over two
    disjoint equalities) is now `equivalent` with its added refusal still named. `counts` gains
    `equivalent`; an equivalent mutant does not change the exit status, but a run whose every
    mutant is equivalent or stillborn exits 3.
  - A mutant on an outcome whose scenario the baseline suite already refused at synthesis (for
    example `ESS-SYNTH-003` on a branch no arrangement reaches), and that no baseline scenario
    takes, is `unwitnessed` (`ESS-MUTATE-004`, exit 3) instead of `survived`; its entry names that
    refusal as `baseline_refusals` (`{code, scenario, subject}`). So is a `from-drop` or
    `transition-to` mutant on a transition that only such outcomes perform, naming each of their
    refusals; `--collect` reads the emitted baseline `ir.json` for which outcomes perform a
    transition. A mutant on a witnessed outcome or transition that no scenario kills is still
    `survived`.
  - The audit writes `ess-mutation-report/3`, and `--emit` writes `ess-mutation-manifest/3`,
    which records `unsatisfiable_guard` on each mutant whose guard the emitter found dead;
    `--emit` reports how many mutants have one. `--collect` still reads the
    `ess-mutation-manifest/2` 0.41.0 wrote and the `/1` before it, and scores no mutant of either
    `equivalent`; a `/1` or `/2` manifest carrying `unsatisfiable_guard` is refused.

### Fixed

- **Synthesis witnesses a `when_subject` guard comparing a link field with an input (#193).**
  `account_id != input.account_id`, where `account_id` is the link to the row's owner and the
  input is of the owner's identity type, was refused as `ESS-SYNTH-003`. The branch the input
  selects when it names the row's own owner is sent that owner; the branch it selects when it
  names another is sent a second owner arranged beside the row, holding a row of its own, so a
  target that ignores the guard, compares with the wrong owner, or asks only whether the named owner
  holds any row, fails. Where the comparison sits in `all:` or `any:` beside another stored
  field, each conjunct and disjunct is witnessed alone with the input bound. Such a row is refused
  as `ESS-SYNTH-003`, naming it, where it lies past the bound on further rows or where the bounded
  search missed it with an input naming an arranged owner leaving it undecided; a row every
  candidate decided and no bounded arrangement meets adds nothing, as for every other guard.
  Under a `cardinality: one` owner relation, a branch that files the row under the owner the input
  names is sent a second owner holding no row, so the owner never holds two. Further rows take
  instance names no earlier step of the scenario binds.
  Both sides are decided on the opaque instance tokens the
  view-filter fix binds: only `==` and `!=` between the link and that input are decided, and an
  ordering, a literal or a text test over either stays refused as before. Where the second owner
  cannot be arranged, the branch is refused as `ESS-SYNTH-004`, naming the owner's entity.

- A suite synthesized from a model whose actors declare `attributes:` records that model's
  `spec_digest` and `contract_digest` (beyond10x/ess#216). Synthesis reads such a model once per
  caller assignment, each time over a copy with the caller's values written in, and the suite took
  its digests from that copy. `ess verify conform run --target interpreted` then refused the very
  specification it had synthesized the suite from ("its spec_digest … is not the suite's
  spec_digest …"), and an adapter binding the model's digest would have refused the suite too. A
  model without actor attributes keeps its suite bytes; a suite synthesized from a different model
  is still refused.

- **Two overlapping accepting guards have a declared answer** (beyond10x/ess#217). `validate`
  accepted `small: amount < 100` beside `flagged: amount > 50`, and nothing said which branch
  `amount: 75` takes. Among the accepting guarded branches of one command, the first declared whose
  guard holds answers; input-guarded refusals are still taken first
  (`docs/design/input-guard-overlap-precedence.md`). An `external:` branch takes its place in the
  same declaration order: an accepting branch declared before it answers an input its guard claims,
  whatever the provider says, which is the order Entity Runtime already applied. No source or suite
  format change. Synthesis holds a target to it for each pair of accepting `when:` branches: a later
  branch's witness refutes every accepting branch declared before it, an external branch's witness
  refutes every accepting branch declared before it, the first-declared branch's scenario also sends
  an input in each overlap and requires that branch, and a branch whose every tried candidate an
  earlier one claims is refused with `ESS-SYNTH-003` naming it. In a command whose branches also read
  the held state, the overlap is sent in the state the scenario arranged. A binding that would force
  an external branch declared after an accepting one is refused like a guarded one.
- **An overlap no scenario sends is listed, not dropped.** A `Decimal` compared with two literals less
  than two apart (`11 < amount < 12`) held no value the witness ladder tried, so the overlap was
  skipped and a branch there was refused as unreachable. Every witness and overlap search now tries
  a second pass at the exact midpoint of each two adjacent literals (`11.5`, `0.15` for
  `amount > 0.1 and amount < 0.2`); a witness the ladder already found is unchanged. An overlap the
  scenario of the branch taken first still does not send — one no candidate reaches, or one arranged
  over a stored row, a replay, a preserved subject or a held state another branch also claims — is
  reported as a note naming both branches, unless the candidates cover every region and none lies
  in both.
- **The interpreter answers by the declared precedence.** It selected every branch whose `when:`
  held and refused the overlap as open, and an Unknown guard anywhere made the call undecidable. It
  now reads input-guarded refusals first (beyond10x/ess#178), then accepting and external branches
  in declaration order, and stops at the first that answers: a later guard it cannot decide no
  longer matters once an earlier branch holds. A forced external branch declared after a holding
  accepting branch is not taken. Entity Runtime already selected this way; tests now pin the
  accepting order and an accepting branch declared before an external one. Suites for models
  without such an overlap keep their bytes.

- **`ess verify diff` names a newtype's `prefix:` change** (beyond10x/ess#219). A `prefix:`
  (ess/15) declared on a newtype is `type/<T>/prefix-added`, which narrows; one dropped is
  `prefix-removed`, which widens; one replaced is `prefix-changed`, which narrows when the new
  prefix extends the old one, widens when the old one extends the new one, and is `changed`
  otherwise. Each is `ess-diff/11` vocabulary (unreleased; `ess-diff/10` shipped in 0.41.0
  without them): an `ess-diff/3`–`/10` writer refuses it, and such a reader refuses it with
  `unsupported_format_version`. The prefix no longer falls to the residual, so such a change is
  no longer reported as `system/<name>/unclassified-changed`. A delta without a prefix change
  keeps its format. The relation compares the declared prefixes: an outer newtype restating its
  inner layer's prefix is reported as narrowed or expanded although its admitted values do not
  move.
- **A type's reading-contract change is reported once.** `reading-contract-changed` was reported
  with a `system/<name>/unclassified-changed` beside it, because the type's `reading` was also
  left to the residual. The delta for such a pair loses that second entry; its format stays
  `ess-diff/3`.

- **Synthesis witnesses a branch selected by a stored counter at its limit (#226).** A branch
  whose stored guard compares a counter with a number literal (`retries >= 3`, `retries == 3`,
  `credits <= 0`), where the counter is moved by `{increment: n}`, was refused as `ESS-SYNTH-003`:
  every row short of the limit decided the guard alike and was one search node, and a row the
  raising command left no longer held a determined value. The stored-row search now follows such a
  counter's value within 16 of each literal its guards compare it with, and carries the value each
  raise leaves, so it repeats the raising command — the guarded command itself, or another one — up
  to the limit. Each side of the limit is witnessed: the branch at the limit is the first row the
  search reaches that holds it, and the row beside it is witnessed once more, and past it for `==`,
  so a target whose limit is off by one either way fails. Each side row sits at the nearest value a
  run of the counter holds there — from the values it is created or set to, moved by its
  increments — so `{increment: 2}` from 0 against `retries >= 3` is witnessed at 2 and 4. A side row
  asserts whichever branch the command answers on it, so a sibling band (`blocked: 3..4` below
  `over: >= 5`) is asserted there rather than refusing the default. The comparison may be a
  conjunct of the guard, a disjunct of an `any:` among its conjuncts, or under `not:`
  (`{not: retries < 3}` is witnessed as `retries >= 3`); at the limit the other disjuncts are
  refuted. A side the model never holds a value on — past a refusal that stops the raises — adds
  none. A side whose nearest value lies farther than 16 from the limit, or that the search does not
  reach within that bound, is refused as `ESS-SYNTH-003` naming the step and the limit, and only
  that row: the branch's own scenario stands. A limit farther than 16 from where the counter can
  be followed, or counters whose followed values exceed the search budget, is refused as
  `ESS-SYNTH-003` naming that bound; a search that left every row a raise moving away from the
  limit reaches no longer claims it. A counter compared with an input (`retries >= input.max`) is
  reached through the input as before. Models without such a guard keep their suites.

- **A relation carried by the entity's own identity** (beyond10x/ess#230). `via:` may name the
  identity of the entity holding the relation: an entity keyed by `user_id` declares
  `{name: user, kind: references, target: demo.provisioning.User, cardinality: one, via: user_id}`,
  a one-to-one link keyed by the same id, and the same relation may be declared from the other
  side. It was refused as `missing_declaration` ("carried by `user_id`, which … does not declare").
  The identity is type-checked against the target's identity as a declared field is.
  `cardinality: many` through an identity, a `references` from an entity to itself through its own
  identity, and an `owns` through the owned entity's identity are refused as
  `conflicting_declaration` naming the cause. The `missing_declaration` hint for an unknown `via:`
  now lists the identity beside the fields.
- The identity-carried relation reaches every consumer: `x-ess-relation` on the identity property
  of the entity schema and `x-ess-entities`, the relations sentence of the generated docs, and the
  identity line of the synthesised Rust `…Data` struct. A `references` is never arranged as an
  owner.
- A `{related: …}` read through an identity follows the relation it carries: through the existing
  subject's identity, through the identity a `creates:` branch fills from its input, and through
  the input a branch names its instance by (`via: input.<field>`), where the identity type alone
  names several entities. Synthesis arranges the referenced row between two decoys and keys the
  subject by it, as for a field-carried reference. A `when_related:` guard on an update or move
  whose input names both the subject and the related row is refused under `arrange_related_row`.
  The identity counts as a carrier only where it carries such a relation to another entity: a
  `creates:` branch cannot read the row it is creating through its own identity, and an earlier
  branch keyed by the same input does not hide the relation that decides a `when_related:` guard.
- Models without the construct keep their bytes and validate as before.

## [0.41.0] — 2026-09-29

### Added

- **`ess/18`**, the source format of this release's new authored constructs. Every construct below
  is refused under an earlier header with `unsupported_format_version`; a model without them keeps
  its bytes and compiled digest.
- **A refusal scoped to some held states** (beyond10x/ess#201). `when_subject_state:` may list
  several states (`[Delivered, Cancelled]`), and a refusal may carry it without naming a subject:
  it reads the subject its siblings name. A command can now accept a re-send in one state no move
  starts from and refuse in the others, where `wrong_state:` gave them all one answer. Each state
  is named once; every state left to the default must be one its move starts from.
  `when_state_changes:` still needs the branch's own move. Synthesis writes one
  `<entity>/state/<S>/refuses/<command>` scenario per wrong state `S`: it witnesses every guarded
  branch that answers `S`, each on its own row arranged and observed in `S` with an input that
  selects it, then the plain wrong-state row where an input still reaches it. An accepting branch
  with a list is witnessed in every state it lists. Entity Runtime lowers a list to membership of
  `$from_state`.
- **`state` in a `when_subject` predicate** (beyond10x/ess#204): the held lifecycle state beside
  the stored fields, `{all: [state == Ready, hold_note != ""]}`. A branch reading it that moves must
  be able to move from every state it may be selected in. Guarded branches select before
  `wrong_state:` applies, so the predicate may name a state no move starts from. Synthesis arranges
  the row in the state and witnesses each conjunct's boundary; Entity Runtime lowers `state` to
  `$from_state`.
- **A guard over a row of another entity** (beyond10x/ess#211). An outcome may carry
  `when_related: {via: input.<field>, exists: false}`, taken when no row of the entity whose
  identity `input.<field>` carries exists, or `when_related: {via: input.<field>, predicate: …}`,
  taken when that row exists and the predicate over its stored fields (and `input.`) holds. It sits
  on any branch, a `creates:` and a refusal that names no subject included, and composes with
  `when:`. One hop, keyed by the other entity's identity only; a lookup by any other field stays out
  of scope. A missing row makes the predicate unknown and selects only the `exists: false` branch,
  which a command with a predicate branch must declare. A missing row is answered by that branch
  before any other, so it carries no `when:`. `existing_instance:` may sit in the same command and
  answers first: the command's own identity is checked before the related row is read. On one
  branch beside a `when_subject*`, `wrong_state`, `unknown_instance`, `existing_instance`,
  `input_absent`, `external` or `replays` key it is `conflicting_declaration`.
- Conformance synthesis witnesses every branch of such a command: `exists: false` with an identity
  no row carries beside two rows that carry others, and each other branch on a related row created
  between two decoys, searched toward the predicates so each side is witnessed. A related predicate
  with two or more connective children is witnessed once more per child, on a row isolating it (a
  conjunct refuted alone, a disjunct held alone), with the branch the command answers there
  asserted; a boundary no arrangement reaches is refused under the branch's scenario id. A creator
  needing a related row of an entity it is already arranging (a folder inside a folder) gives way
  to the next creator. Where the related row is the row the creation is owned by, through the same
  input field, it is arranged once. A driver running such a command for another scenario arranges
  the related row first, and each further row it creates carries its own identity and its own
  related row. Families that would send the command without a related row (boundaries, unknown
  identities, illegal moves) refuse with the new strategy `arrange_related_row` named.
- The interpreted target reports a scenario of such a command `unsupported`, naming the guard.
  Entity Runtime refuses the command with `RelatedGuardUnsupported`.
- **An event binding reads the delivery context its event arrived with (`ess/18`, beyond10x/ess#195).**
  A binding declares `when.context_fields` (a typed record separate from the payload) and
  `when.context_authority` (the external channel whose authority binds it), and reads a field as
  `context.<field>` in `mapping:`. The context is admitted only for an event that no command
  outcome emits and no binding escalates into. Beside `periodic:` it is refused. Below `ess/18`,
  both the keys and `context.<field>` are refused, in YAML and JSON sources. A missing or
  undeclared context field is a refusal, never a payload lookup, and `event.<channel>` is still
  not a field. The compiler resolves the context into `ResolvedBinding.context`, beside the
  unchanged event cause, and the mapping value into `ResolvedMappingValue::DeliveryContext`. A
  binding without a context keeps its bytes. The domain cause is
  `BindingCause::External { event, authority, context_fields }`. `ess verify diff` reports a
  context change as a cause change, rendered with the event, the channel and the context fields
  (each with its type and any `wire` name) on each side. A context field's `display` or
  `summary` is documentation and gets its own kind: `context-field-display-changed` or
  `context-field-summary-changed`.
- **Conformance delivers such an event itself (suite/30 and /31).** The new target method is
  `deliver_event`. It is optional, and its default answer is unsupported, which records the
  scenario `unsupported` with the target's reason. The new steps are `deliver_event` and
  `expect_every_invocation`. The `mapping` scenario delivers one event under two contexts and
  requires each invocation to carry its own. The `delivery` scenario redelivers the second
  occurrence and requires every invocation for it to carry the second context, so a redelivery
  carries its original context. Each mapped context value differs between the two deliveries.
  Within each delivery it also shares no value, at any depth, with any payload value or other
  context value, whatever their names and types. That includes a flag inside a payload struct
  and a list element. So a target that reads the context from the payload, or swaps two context
  fields, fails. Values are chosen within what each type's invariants admit. Where no admitted
  values keep the fields apart, only `mapping` and `delivery` are refused, and the reason names
  the two values that collide. Two mapped `Boolean` context fields beside a `Boolean` payload
  field are one such case. `flow` and `on-failure` are still synthesized. Go and TypeScript
  generation refuse these suites.
- AsyncAPI carries the declared delivery context on the reaction and a `delivery_context` mapped
  source. Generated docs name the channel and its fields. The synthesis plan owes the delivery
  to the host, as an external obligation.

### Changed

- Before `ess/18`, a mapping value written `context.<x>` was literal text. It is now refused as a
  delivery-context reference that nothing declares.
- **`ess-diff/10` (unreleased).** A binding cause change whose before or after is an `external`
  cause (an `ess/18` delivery context) needs `ess-diff/10`, and so do the two context-field
  documentation kinds. Writing it as `ess-diff/3` to `/9` is
  refused, and readers of those formats refuse it with `unsupported_format_version`. Every other
  change keeps its earlier format.
- Below `ess/18`, `state` in a `when_subject` predicate is refused as `unsupported_format_version`
  (it was `unobservable_fact`).
- `ess verify conform mutate` writes `ess-mutation-report/2`, and `--emit` writes
  `ess-mutation-manifest/2`. `--collect` still reads an `ess-mutation-manifest/1` emission.
- A mutant whose suite gained synthesis refusals the baseline's does not have, and that no scored
  scenario killed, is now `unwitnessed` (`ESS-MUTATE-004`, exit 3) instead of `survived`. Every
  mutant entry lists the refusals it added as `added_refusals` (`{code, scenario}` or
  `{code, subject}`), and the text output names them beside the verdict. The manifest records each
  suite's refusals as `refused`. (#203)
- A baseline is red (`ESS-MUTATE-001`) only when a scenario failed or ended `error`, on both
  `--target` and `--collect`. Baseline scenarios reported `unsupported` or `skipped` are listed as
  `baseline.not_scored` with their status, and each mutant is scored on the scenarios the baseline
  executed. A mutant scenario the baseline reported but did not execute is listed on the mutant as
  `excluded`. A baseline that executed nothing is refused with `nothing scored` (exit 3). `--target
  interpreted` on a specification with views now scores instead of being refused. (#210)

### Fixed

- Conformance synthesis arranges a stored-row search from every creating command, not only the
  first one. Creations are tried in command-name order (the order the IR keeps commands in), each
  within its own node budget. A `when_subject:` branch that only a later creation's row selects is
  now witnessed. A creation that cannot leave a row gives way to the next one, and synthesis
  refuses only when every creation fails, keeping the first creation's cause. The lifecycle
  arrangement also tries the next creation when the one on the shortest route cannot be arranged.
  (beyond10x/ess#198)
- An input-guarded refusal on a command that addresses an existing record keeps its plain send,
  because the input refusal is answered before existence. It now also has an arranged half: the
  record is created through a declared creation and driven to a state the command runs from, then
  the refused input is sent for it, and the scenario requires the error and no event. Where an
  identity view shows the row, it also requires the row unchanged. If the record cannot be
  arranged, the scenario is withdrawn and refused at synthesis with the arrangement's cause, rather
  than filed only to be skipped at run time. A refusal whose guard reads the identity field stays a
  plain send. (beyond10x/ess#209)
- An input-guarded refusal's witness now also refutes every overlapping sibling input-guarded
  refusal, so each send selects exactly one declared outcome. Where no input does that, synthesis
  refuses the scenario and names both guards. (beyond10x/ess#209)
- A further source of a multi-source transition can now be arranged through a branch that a stored
  fact selects, the same way that branch's own scenarios are arranged. The stored-row fallback
  search runs under the further instance's own name. Owner arrangement still does not fall back.
  (beyond10x/ess#199)
- A `Map` command input is no longer witnessed as `{}` (beyond10x/ess#196). Synthesis sends one
  entry — the key is the key primitive's own witness at the map's path, spelled as a setup key is
  (`"tags"`, `1`, `true`), and the value is built at `<map>.0` like a list element — so a `sets:` or
  payload copy of a map is asserted to hold that entry, and a target that drops or empties it fails.
  A further instance moves the key and the value, so an update that writes a map is sent a value
  different from the prior one (as #161 does for scalars). `<map>.count` is now a fact on command
  input, so a `.count` guard over a map is decided and tried at the empty map and at the lengths
  either side of its literal. A map keyed by `Decimal` (no setup spelling), or whose value has no
  finite witness, is still `{}`. No suite format change; the committed gatepass suite is
  regenerated (`notes` now carries one entry).
- A system precondition can now open a session whose command takes a list, map or struct
  (beyond10x/ess#205). A precondition's literal input is checked against the input's declared type
  all the way down: a list against its element type, a map against its key spelling and value
  type, a struct against its declared fields, its required fields and its invariants, and `null`
  wherever the type is optional. Each scalar leaf is checked exactly as an `example:` is. A `Json`
  or `Binary64` leaf and a union literal are still refused. Before this fix, `accounts: []` was
  refused as "not a scalar", leaving the input out was refused as missing, and a fixture reference
  was refused by both generated explorers.
- The generated Go and TypeScript explorers now send a precondition whose command they leave out of
  sequences only because they cannot draw one of its inputs (a list, for example). The precondition
  supplies that input as a literal. The model then starts from the row it leaves, and a target
  that stores a different value is reported as a setup failure. No sequence draws that command,
  and it is still listed as excluded.
- A precondition literal is now checked the way the conformance setup reader checks a value. Every
  newtype invariant around a list, map or struct applies to the whole literal. A struct invariant
  reads nested members and list `.count`, and it must be true (unknown is refused). A member whose
  type allows absence through a newtype over `Optional` may be left out. The row a precondition
  creates is checked against its entity's invariants. `{fixture: name}` is read as a fixture
  reference only on an input that has a fixture input; anywhere else it is a literal
  (beyond10x/ess#205).
- The branch a precondition selects is now decided over its literal input the way the interpreter
  decides it: a guard over a list count or a struct member, and `defined()` over a structured value.
  The created row is also checked against literal `sets:` values, `{input: x, else: …}` fallbacks and
  struct sources. The conformance setup reader now treats a newtype over `Optional` as optional, as
  validation does (beyond10x/ess#205).
- **Synthesis binds a view filter over the identity or a link field (#193).** The identity of a row
  a scenario made, every field an arrangement filled with an instance (the link to an owner), and
  every view parameter sent as one are bound as opaque tokens, one per instance. `id == param.id`
  is decided and read with the created row's identity as `param.id`; `account_id == param.account`
  is read with the arranged owner. Before, both were refused as `ESS-SYNTH-005`. A parameter compared
  with the identity or a link field is bound from that comparison, whatever it is named, when it is
  declared at the field's type. Only `==` and `!=` between two tokens are decided: the same token is
  equal, two instances of one type (a captured instance, or the identity a `creates:` branch
  publishes) are different; an ordering, a literal, a text test or a length over an identity stays
  refused as before. Where such a filter holds the scenario's row, a further instance the filter
  refuses is arranged and asserted `Excludes`, so a target that ignores the filter fails; for a
  filter over the identity it is created under the subject's own owner, so a read answering the
  owner's rows fails too. An ordered list read by the owner (`account_id == param.account` with
  `order_by:`) arranges its second row under the same owner; it was refused as `ESS-SYNTH-014`.
  A filter over the link gets a row under another owner asserted `Excludes`, also where the view
  projects the link and not the identity. An owner is given several rows only where the owning
  relation is `cardinality: many`; under `cardinality: one` the by-id row goes under a second
  owner, aggregate rows each get their own, and an ordered list read by the owner stays refused as
  `ESS-SYNTH-014`, now naming the cardinality.
- **An aggregate view grouped by a link field is synthesized (#193).** Rows of one group are created
  under one arranged owner, each group under its own, and each group is asserted with the owner's
  identity as its key. Before, the view was refused as `ESS-SYNTH-017`. Rows given one value of a
  link the view aggregates (`count_distinct: account_id`) share an owner too. An aggregate whose
  group keys are all scoped (`group_by: [account_id, memo]`) gains a group repeating the later
  keys under another first key, so a target dropping the first key fails.
- A filter reading `defined(<link field>)` on a row whose link the arrangement filled with an
  instance is now `true`; it was evaluated `false`.
- Synthesis separates the inputs a `sets-retarget` mutant joins, even where more same-typed inputs
  feed `sets:` than the type has values (beyond10x/ess#202). Within each branch, every `sets:`
  source is paired with each input of its type that no `sets:` entry reads — the input a retarget
  leaves behind, whether it retargets onto an input feeding another field or onto one only a
  payload or guard reads. Every such pair is sent apart where it can be and pinned, so no later
  move gives it one value again; pairs the model shows joined (one input into two fields, or an
  unread input named like the field) go first. This holds whether field and input names match or
  not, and also on branches whose row and input the stored-row search chooses. Where a joined pair
  cannot be sent apart, the synthesis carries a new note, `UnseparatedSources`, naming the
  scenario and the two inputs; a note never names a scenario the finished suite does not hold.
  Committed suites of unmutated specifications are unchanged.

## [0.40.0] — 2026-09-28

### Added

- **`ess-composition/3`: reader-side conformance (#191).** A `conformances:` entry may carry
  `reader: true`, asserting that the consumer's type reads every value the imported type allows.
  Beyond the `/2` rule it may read an imported newtype, through any chain, as what it wraps; an
  enum as `String` (`Optional<String>` where the imported enum is optional); enum variants by wire
  name, with every imported wire name present; a value that is always a JSON object (a struct, or a
  map with `String` keys) as `Map<String, Json>`; and a subset of a struct's fields, where an extra
  local field is compared with the imported field sharing its wire name, omitted or not, and one
  that meets none is `Optional` and not `null_when_absent`. Anything that could reject an imported
  value stays `type_conformance_drift`: a different primitive, a missing wire name, a local field
  required where the imported one may be absent, `Json` read as any map (it may be an array or a
  scalar), an extra field reading an imported key as another type. `reader: true` also asserts
  that the consumer's reader ignores keys it does not declare; ESS-generated closed types
  (`additionalProperties: false`, `deny_unknown_fields`) do not, so a consumer reading through
  them must not use `reader` for a field subset. An entry without `reader` is compared exactly as
  before. A `/1` or `/2` document carrying `reader`, whatever its value (`null` included), is
  refused as `unsupported_format`; `/2` documents keep their meaning and their authored, compiled
  and client-plan bytes.

### Changed

- The generated Go and TypeScript packages grow the target surface the new suite versions need:
  Go `CommandRequest.Caller`, `ViewResult.Total` and the optional `AbsentInputTarget` and
  `RepeatedOutcomeTarget`; TypeScript optional `executeCommandWithoutInput` and
  `configureExternalOutcomeRepeatedly`, `CommandRequest.caller` and `ViewResult.total`. A target
  without an optional method has the scenarios that need it reported skipped (unsupported), never
  passed. Request values past 2^53 reach a TypeScript target as a `JsonNumber` (`RequestValue`),
  and a TypeScript target's answers are read as `JSON.stringify` reads them.

### Fixed

- The generated Go and TypeScript runtimes run every suite version the same release synthesizes,
  `ess-conformance/22` to `/27` included (TypeScript also `/12` to `/17`), instead of refusing it
  with `suite admission: unsupported suite version` and zero verdicts (#188). An unchanged
  specification whose nested `sets:` struct has one generated leaf synthesizes `/26`, and ran on
  0.36.0 but not on 0.38.0 or 0.39.0. The runtimes now execute dotted-leaf payload and row values,
  subject absence and whole-view preservation, presence policies on payload leaves and response
  fields, a command sent with no input, `caller`, `now_offset`, `changed_by`, `page` with a view
  total, bounded retries (`times`, `count`, `final-failure`) and `defined()` over `Optional`
  aggregates, and give the Rust runner's verdict per scenario on the repository's fixtures. The Go
  runtime now also holds an eventually observed event to its payload and shape, a named event
  value or dotted leaf to being carried, and list, map and union leaves to their types. A test
  fails if the synthesizer can write a suite version either runtime does not admit.
- The generated Go and TypeScript conformance packages describe what their runner does
  (#186). `CommandResult.Outcome` (`outcome` in TypeScript) now says a refusal returns the
  refusing outcome's name, which the runner has always compared. For suites at
  `ess-conformance/5` and later, the package README's run instructions state that the runner
  executes only with `ESS_REPORT_FORMAT=2` and stops before the first scenario without it. The
  TypeScript runner's refusal names the actual rule. `ess verify conform synthesize --target
  go|typescript` refuses a suite version its generated runner would refuse at admission instead of
  writing a package that cannot run, and `--help` no longer says `--target ir` writes
  `ess-conformance/1`.
- A name written as two different kinds (a command and an event, say), or a type name written
  twice, is now refused as a duplicate even when one of the declarations fails its own conversion
  or sits in a file with no `domain:`. Before, the refusal appeared only once both copies were
  sound and in a domain, so fixing one error revealed a second fault that had been there all along.
- Every extra writing of a name is refused exactly once. Two sound copies of one kind were refused
  twice, once per reporter; the second refusal is gone. The remaining refusal's hint names the file
  that wrote the name first when that is another file, and both domains when the copies are filed
  under different ones.
- A repeated name filed under a domain that cannot hold it is now refused for that as well, rather
  than only after the duplicate is removed.
- The document schema publishes the charset ESS already enforces on ten name positions that were a
  bare `type: string`: component, command-line binary, command-group and binding names, topology
  workload keys, transition names, selection input and selector names, and a selection mapping's
  selector and path. A schema-aware editor now refuses the spellings `ess validate` already
  refused (for example `Invoice_Service` or `serve--hosted`); no document that validated before is
  refused now, so no format version changes.
- A refusal is no longer cited at a line belonging to another construct when the trailing-key
  guess for its path (`<last>:`) happens to occur exactly once elsewhere. No guess is built for an
  element of a list written `- name: <x>` (`outcomes`, `input`, `fields`, `params`, `response`,
  actor `attributes`, entity `relations`; a system precondition's `input` map keeps its guess),
  and once the refused declaration is located, any other guess is reported only inside that
  declaration's list item. Relation, attribute and response refusals are now cited at the entity,
  actor or command they belong to. Paths with no declaration needle, such as
  `topology.workloads.<component>`, are still cited at their key.
- The Go and TypeScript concurrent explorers record view reads: they draw reads from the seed beside
  commands (a specification with no views draws exactly as before), send each client's last command
  token on `read_your_writes` reads, and write the answer's row identities as `rows` on a returned
  read, so `check-history` judges stale reads and phantom rows. A read keeps every row it answered,
  less at most one unnamed row per lost creation of the view's entity invoked before it returned.
- `ess-history-adapter/1` is specified in `models/recorded-log-adapter/` and published as
  `schemas/ess-history-adapter.schema.json`, which admits exactly what `import-history` reads; the
  reader refuses every spelling the model does not declare (YAML local tags, arrays and nulls in
  JSON, a field or completion word written twice).
- `verify conform synthesize` writes the `state/<S>/refuses/<command>` scenario for a command whose
  sibling branch combines `when:` over the input with `when_subject:` over the subject (#192): a
  guarded branch is selected in any state before `wrong_state:` applies, so the witness misses an
  input-only branch through its input, a branch guarded by the stored row alone through the row,
  and a branch needing both through either. Complementary input guards on two siblings no longer
  refuse the scenario with ESS-SYNTH-003; where no row refutes every stored guard, it is refused
  naming the input and stored guards.

## [0.39.0] — 2026-09-28

### Added

- Concurrent history conformance (#189, `docs/design/concurrent-history-conformance.md`): every
  earlier check drives a target with one client, one call at a time; these record several clients
  at once and search for an order the specification's own model accepts.
- The Rust interpreter executes commands from the model: `ess verify conform run --target
  interpreted --path SPEC` runs outcomes, transitions, `sets:` writes, emitted events and declared
  refusals, and refuses a specification whose `spec_digest` is not the suite's. Views and
  bindings are not interpreted yet; a scenario that reads one is an unsatisfied obligation.
- `ess-history/1`: one run of several clients, each call with its client, command, subject,
  invoke and return instants, `Returned` or `Indeterminate` completion and outcome, plus the rows
  of a view read and the `retry_of` of a retried request. Specified in `models/concurrent-history/`
  and published as `schemas/ess-history.schema.json`.
- `ess verify conform check-history --history FILE`: Wing–Gong–Lowe linearizability search over
  the interpreter, partitioned by subject, within `--budget` model executions (default 1,000,000).
  A call that never answered is placed after every other one. Exit 0 linearizable, 1 violation
  (the longest partial order and a shrunk history that still violates), 3 unknown when the budget
  ran out, which is never a pass, 2 refused. The same history and budget print the same report;
  `--format json` prints it as JSON.
- The same check holds each view to its declared consistency: a `read_your_writes` read is judged
  per client session, and an `eventual` view must converge once the writes stop, after at most
  `--settle` behind reads per session (default 4; a count of reads, not of instants).
- `ExploreConcurrent` (Go) and `exploreConcurrent` (TypeScript) in the emitted conformance
  packages drive 2–4 clients against a target on a seeded logical clock, write
  `history-<seed>.json` and call `ess` to check it; one seed writes the same bytes in both ports.
  With `Inject`/`inject`, they inject every fault the specification declares and no other: a second
  delivery for `delivery: at_least_once`, a client retry for `replays:`, and a delayed or
  unanswered answer for another `external:` branch. No restart is injected.
- `ess verify conform web --history FILE [--out DIR]` draws a checked history as one
  self-contained `index.html`: a lane per client, each call's invoke–return bar, the linearization
  points found, and for a violation the failing call, the call it conflicts with and the shrunk
  history. It exits 0 whatever the verdict.
- `ess verify conform import-history --log FILE --adapter FILE [--output FILE]` converts a JSON
  Lines call log into `ess-history/1` through an `ess-history-adapter/1` document mapping each
  field to a JSON pointer or `absent`. Nothing is guessed: a field a call cannot be judged without
  is refused by line and field (exit 2); every other missing field is a coverage gap on stderr and
  in `FILE.gaps.json`.
- Four planted faults that no earlier check catches: `LostUpdate` and
  `StaleReadUnderReadYourWrites` are caught by a recorded concurrent history,
  `DoubleApplyOnRedelivery` and `RetryCreatesSecondEntity` only by declared fault injection.
- Direct library returns: `returns: true` in source `ess/17`, literal `response:` assertions in
  authored `ess-scenario/4`, and typed direct-response observations in suites `ess-conformance/28`
  and `/29`. The Rust runner checks actual return values without invented events or persistence;
  unsupported Go/TypeScript generation refuses explicitly. Released source `ess/16` and suites
  `/26` and `/27` retain their existing meaning and bytes.

## [0.38.0] — 2026-09-28

### Added

- Source format `ess/16` collects the round-3 retrofit constructs (#162–#179). Each is refused
  under an earlier header as `unsupported_format_version`; suites carrying a new step or
  expectation take `ess-conformance/26` (ordinary) and `/27` (coverage), which the Go and
  TypeScript runtimes refuse by version. A suite without them keeps its earlier format and bytes.
- `{input: <field>, else: <literal>}` in `payload:` and `sets:` (#163): the literal is checked
  and refused exactly as a bare literal in that place. An outcome scenario with a literal fallback
  sends the input and asserts it, then invokes the branch again without it and asserts the literal.
- `defined(x)` and `missing(x)` accept an `Optional` struct, list or map (#176). An entity
  invariant can require an optional field to be gone outside a state
  (`any: [state == Paused, {not: "defined(metrics)"}]`), checked after every branch that changes
  the entity. Rust, Go and TypeScript read a present struct, list or map as defined even when
  empty, and `null` as absent.
- A nested `sets:`/payload struct with an undetermined leaf is asserted leaf by leaf under dotted
  paths (`lead.number`) in the event payload and the view row; the generated leaf by the payload
  shape (#179).
- `input_absent: true` with an `error:` answers a request with no input at all, as opposed to `{}`
  (#170). Conformance gets an `execute_command_without_input` step, OpenAPI marks the body not
  required, and code targets refuse the branch by name. A guard that cannot hold because it needs
  a required path absent is refused with a hint naming `input_absent:`.
- `{related: {via: <field>, field: <field>}}` (#166): a `payload:` or `sets:` value read from a
  field of the row the subject, its input, or a `creates:` field references. Synthesis arranges
  the referenced row between two decoys, so a read of another, the first or the last row, or an
  earlier copy, fails.
- An ungrouped aggregate view with no parameter (#148) is witnessed instead of refused with
  ESS-SYNTH-016: the scenario snapshots the view and asserts the change in every `count` and
  `sum` (new `changed_by` view expectation). Decimal aggregate inputs are arranged as whole
  amounts; a concurrent writer to the source can fail a correct shared target.
- A command `when:` can order a `Timestamp` input against the current time: `now`, `now - 60s`,
  `now + 5m` (#171). Synthesis witnesses it one second either side of the boundary, suites carry
  the value as `now_offset`, and `ess verify conform run` resolves it from the machine clock; the
  library default stays deterministic. Entity Runtime refuses the guard (`CurrentTimeUnsupported`).
- An outcome can be selected by whether the addressed record exists (#164): `unknown_instance:
  true` on a `creates:` beside the `updates:`/`moves:` of the same record (create or update), or
  `existing_instance: true` with an `error:` beside a creation (create or refuse). Conformance
  witnesses both with calls sharing one identity; the served surface answers `existing_instance:`
  with 409; code targets and Entity Runtime refuse both by name.
- `attributes:` on an actor, read as `{caller: <attribute>}` in `payload:`/`sets:` and as
  `caller.<attribute>` in `when:`/`when_subject:` equality guards (#168). Conformance command steps
  carry `caller`, synthesis runs a refusal the caller decides as two callers, OpenAPI answers 403
  for it, and Entity Runtime refuses caller reads with `CallerUnsupported`.
- A binding can bound its retry: `on_failure: {retry: {attempts: 3, final: [<refusal>]}}` (#165).
  `final` names refusals of the invoked command that end the retry at once; after the last attempt
  the event is lost. Conformance requires exactly `attempts` invocations with a retried refusal
  forced, and one with a final refusal, watched for the whole eventual window. Generated Rust, Go
  and Web targets refuse the bound by name.
- A view with `order_by:` can declare `paging: {page, size, first_page, total}` (#174).
  Conformance reads three pages with the new `page` expectation: two one-row pages and one partial
  page. OpenAPI documents page and size and an optional `total`; code targets refuse paged views
  by name; `ess-diff/9` adds `paging-changed`. The caller-supplied free-form filter of #174 is
  declined.
- An outcome can change every record a filter selects: `instances: {where: …}` on `moves:`/`updates:`, with `{count: changed}` for the number changed (`ess/16`, #167); an outcome with one subject can change other records with `affects: [{entity, where, sets}]`, where `where` may read `subject.<field>` (#175). Conformance arranges two matching rows, one non-matching row and, for a move, one row outside its `from` states, and requires exactly the matching rows changed and the count right. Entity Runtime refuses both (`SetEffectUnsupported`); Rust, Go, Web and Clap synthesis refuse them by name; `ess-diff/9` adds `outcome-set-effect-changed`.
- `ess-composition/2` (#162): a composition may reference any type declared in a domain the
  selected component owns, and `conformances:` asserts that a consumer's local type matches an
  imported component type; any difference other than a consumer treating a required value as
  optional is refused as `type_conformance_drift`. `ess-composition/1` keeps its rule and bytes.

### Changed

- An `Optional<T>` input reads as `T` in a default branch once a sibling refuses exactly its
  absence, and in a branch whose own guard requires `defined(x)` (#169); copying it into a
  required field needs no `conversions:` entry.
- An input-guarded refusal (`when:` + `error:`) is taken before any accepting branch whose input
  guard it overlaps (#178); synthesis sends it at every overlap point, a shadowed branch is refused
  naming the refusal, and Entity Runtime lowering orders these refusals first.
- A `when_subject:` command whose entity has only `eventual` views gets scenarios for every branch
  (#172), and `state/<S>/refuses/<command>` is written for a `when_subject:` command with a
  guard-less fallback; the internal ESS-SYNTH-008 "drifted apart" message is gone (#173).
- Synthesis witnesses guards over many inputs (seven comparisons in one `all`) instead of
  refusing with ESS-SYNTH-003 after 64 candidates (#155 follow-up).
- Synthesis asserts a view whose filter reads a row field over a row that filter matches;
  case-insensitive filters are also asserted over a row with the literal in its other ASCII case.

## [0.37.0] — 2026-09-27

### Added

- Outcome shapes, source format `ess/15` (`docs/design/outcome-shapes.md`): `unknown_instance:`
  answers an identity no record carries, before an external not-found refusal and `wrong_state`
  (#145); `deletes:` removes the subject, and synthesis asserts it is gone from every
  read-your-writes view and that a re-send gets the unknown-instance answer (#151); `into:` creates
  into a declared state, and generated Rust gets one constructor per creation state (#150);
  `accepts: nothing` declares an accepted no-op without a subject (#144); system-level
  `preconditions:` run before every scenario and explorer sequence and must select exactly one
  success branch (#152). Suites using the new steps take `ess-conformance/22` and `/23`; Entity
  Runtime refuses the shapes (`OutcomeShapeUnsupported`).
- Aggregates over and group keys of `Optional` fields, source format `ess/15` (#148):
  `aggregate: {sum: duration, skip_absent: true}` skips absent values with SQL semantics, and an
  optional group key makes the absent value its own group. Synthesis arranges one absent row per
  skipping input.
- `prefix:` on a `String` newtype (#146), a `Json` primitive (#138), a field-level
  `presence: null_when_absent | omitted_when_absent` on `Optional` fields (#139), and the nested
  `naming: {wire: …}` spelling on fields (#142), source format `ess/15` for the first three.
  Presence is enforced in payload shapes and responses; suites carrying it take
  `ess-conformance/24` and `/25`. Generated Rust, Go, web and CLI targets refuse `Json` by name,
  as they refuse `Binary64`. (`docs/design/wire-presence-json-prefix.md`)
- A field name may start with underscores before its first letter (`_url`), everywhere a field is
  named, including fact paths and the Go, TypeScript and browser runtimes (#141).
- A map key may be a newtype of an admitted key primitive; it resolves to that primitive while the
  specification, authored scenarios and CLI contracts are read (#143).
- `ess verify conform mutate --emit DIR` writes each mutant's suite for a project's own runner and
  `--collect DIR` scores the reports it wrote (#153).
- The Go and TypeScript model explorers take `external:` branches through the target's external
  control and report reach per branch (#156).
- `ess specify toolchain install|list|which`: an exact `requires: ess X.Y.Z` pin makes any `ess`
  run that release from a verified per-version cache (#147).
- A `when_subject` predicate may compare a stored field with the command's input,
  `recording_id != input.recording_id`, source format `ess/15` (#157). The finite partition treats
  such a guard as open, so a default is required. Synthesis arranges the row and sends the input
  equal to the stored value for one side and different for the other. Entity Runtime lowers the
  operand to the command's arguments. A stored field named `input` keeps being read as itself.
- `equals_ignore_case` (one text literal) and `in_ignore_case` (a list of them) over `String` and
  its newtypes, ASCII case folding only, source format `ess/15` (#140). Rust, Go and TypeScript
  evaluate them identically; synthesis witnesses the guarded branch with the literal in the other
  case and the default with one character changed. Suites carrying one in a view expectation take
  `ess-conformance/20` and `/21`. Entity Runtime lowering and `infra-spec/1` refuse them
  (`CaseFoldUnsupported`). (`docs/design/value-expressions.md` E6, E7)

### Changed

- Synthesis kills more mutants: a state dropped from an all-states transition gets its refusal
  scenario (#154); `any:` guards are witnessed once per disjunct and `all:` once per conjunct,
  over inputs and stored fields (#155); ordering boundaries are witnessed on both sides, including
  `.count` and near zero (#160); same-typed sources are sent apart and a written value is arranged
  over a different prior value (#161). Committed generated suites are unchanged.
- A wrong-state refusal whose subject no immediate view fully covers is witnessed over the fields
  the declared views publish, with `Note::PartialObservation` naming what is left out; the refusal's
  help line points at declaring a view (#132).

## [0.36.0] — 2026-09-27

### Added

- Value expressions in `payload:` and `sets:`, source format `ess/14`: `{subject: <field>}` reads
  the addressed entity before the outcome (#133), `{increment: <number>}` adds to a stored
  `Integer` or `Decimal` and `{generated: true}` is admitted in `sets:` (#134), `{input: <field>,
  else: {generated: true}}` takes an optional input or a minted value (#137), and a nested mapping
  gives each field of a struct-typed target its own source (#136). Synthesis asserts each value
  where the arrangement determined what it reads. Entity Runtime lowering refuses them
  (`ValueExpressionUnsupported`). Models without them keep their IR bytes.
  (`docs/design/value-expressions.md`)
- A literal over a `Decimal` target, quoted or unquoted, in every format (#135).

### Fixed

- The text `subject.<field>` in `payload:` or `sets:` is refused as `misspelled_reference`,
  naming `{subject: <field>}`; it compiled as the literal text (#133).
- A synthesized suite compares a payload literal over an `Integer`, `Boolean` or `Decimal` field
  with the value it spells, where it compared the text: `retries: 0` required the string `"0"`.

## [0.35.1] — 2026-09-27

### Fixed

- An unknown instance is answered by the command's declared not-found outcome, not its
  `wrong_state` outcome. Since 0.34 synthesis sent a fresh identity to a command declaring both
  (`not-found` and `wrong-state`) and required `wrong-state`, so an implementation
  answering the outcome its own specification declares for a missing record failed. A not-found
  outcome is an `external:` refusal without input guard whose `error:` carries a field of the
  identity's type; its scenario now sends the fresh identity instead of injecting the cause, and
  the command gets no `…/outcome/wrong-state` scenario. A command declaring no such outcome keeps
  the 0.34 rule; one declaring two gets a `note:` and neither is assumed. No format change.

- `ess verify bindings --live --observation-out` and `cargo xtask infra-acceptance --scratch` no
  longer take a `.git` directory Git cannot open (one holding only `info/exclude`, as a harness
  leaves in a directory that is no repository) for a checkout. A `.git` directory holding `HEAD`,
  `objects`, `refs` or `commondir`, a `.git` file, a `.git` symlink and an unreadable marker are
  still refused. Both guards share one rule; the xtask check previously also refused an empty
  `.git` directory and admitted an unreadable one.
- `cargo xtask docs` reads every phrasing the published documents have used for an unreleased
  format — "not yet released", "not released", "next release", "upcoming" and "not yet shipped"
  as well as "unreleased" — where it read only the last, and missed `ess/13` called "not yet
  released" after 0.35.0 shipped it. A bare `/N` counts for the family named before it on the line,
  as the revised-envelope table writes `ess-scenario/` and `/3`. It tracks the release of every
  family the version history gives one (`ess-scenario`, `ess-normalization`, the revised
  envelopes and `infra-*` besides `ess`, `ess-diff` and `ess-conformance`), and refuses a family
  the history gives a release that it does not track.
- The two ess-xtask regressions that execute the schema-metadata guard no longer fail when the
  caller sets `CARGO_TARGET_DIR`, a job count, a debug profile or a compiler wrapper: they decide
  over controlled build and process facts, and one now asserts that the same authority refuses each
  of the four. Production qualification still reads this build and this process and refuses
  exactly what it refused.

## [0.35.0] — 2026-09-26

### Added

- Typed pre-execution fixture values: a command's `fixture_inputs:` (source format `ess/13`) and
  authored `fixtures:` with `{$fixture: name}` references (`ess-scenario/3`) compile to suites
  `ess-conformance/18`/`19`. Rust, Go and TypeScript resolve and type-check the values from an
  independent provider before `BeginScenario`, copy them per scenario, and compare the first direct
  event occurrence with them. Invalid values stop before target activity; a missing provider is an
  explicit skip; browser replay refuses fixtures. Fixture-free models and suites keep their bytes.
  (#58)

### Fixed

- `schemas/generated/ess.schema.json` describes `ExternalRef` as the `provider:key` string and a
  periodic cause's `every` (`Period`) as the `PT<seconds>S` string ESS reads and writes, instead of
  an object with `provider`/`reference` and a bare integer. Each pattern admits exactly what the
  parser reads, held by a parity test over the committed schema. No source format changes.

## [0.34.0] — 2026-09-26

### Added

- String predicate operators `starts_with`, `ends_with` and `contains` (map form, `String` and its
  newtypes, byte-wise and case-sensitive) in every predicate position, source format `ess/8`.
  Synthesis witnesses both branches; suites carrying one take `ess-conformance/14`/`15`; Rust and Go
  evaluate them, TypeScript and the browser refuse them by version. entity-core is pinned by rev to
  `718a702` (beyond10x/entity-runtime#40). (#95)
- `when_subject: {predicate: …}` guards an outcome by a predicate over the addressed entity's stored
  fields, source format `ess/9`; refusals read the sibling subject; conformance arranges the row
  through `sets:` mappings, adds rows refuting one conjunct at a time and an absent-subject witness.
  `{field, equals}` keeps `ess/6` and its bytes. Timestamp orderings lower to entity-core
  `before`/`after`; text orderings are refused at lowering. (#75)
- Aggregate views: `group_by:` and field `aggregate:` (`count`, `count_distinct`, `sum`, `min`, `max`,
  `avg`), source format `ess/10`, `ess-conformance/16`/`17`, `ess-diff/7`, `ESS-SYNTH-016`/`017`.
  Empty groups are absent; `avg` is `Optional<Decimal>`, 6 places half-even. Models without aggregate
  views keep their IR bytes. (#96)
- Synthesis gives both sides of a presence guard a scenario by omitting the optional; command-input
  lists publish `.count` and their elements, and `.count`, `exists`, `forall` and positional guards
  are synthesized. (#93, #94)
- `website/docs/reference/predicates.md` lists every predicate form, where it is accepted and what
  synthesis can witness; a test runs every example on it. (#92)
- A `String` newtype may declare `alphabet:`, a command input `example:`, and `.count` on a `String`
  is its length in Unicode scalar values in every predicate position (source format `ess/11`).
  Synthesis draws text from the alphabet, starts from the example and tries lengths either side of a
  `.count` literal up to 1024, for text and lists; beyond that `ESS-SYNTH-018`. `ess-diff/8` reports
  `alphabet-changed` and `input-example-changed`. (#103, #104)
- `outcome_groups:` declares one external refusal once for a command list or an `actor:`/`domain:`
  selector (with `except:`), source format `ess/12`; it expands before validation and compiles to the
  same IR as copying the outcome by hand. A same-named outcome is refused as `ESS-COMMAND-006`. (#105)
- `ess-inputs/2` adds optional `requires: ess X.Y[.Z]`: an older `ess` refuses naming the release and
  `b10x upgrade`, a newer one warns once, `--strict-requires` refuses. `ess-output-state/2` records the
  producer, and a regeneration by another release prints a note. (#106)
- A literal in `sets:` or `payload:` may be an unquoted YAML boolean or integer, compiling to the
  quoted form's bytes; over text or an enum it is refused with `quote it`. (#113)
- An unknown instance has a declared answer: a `moves:`/`updates:` command whose `instance:` names no
  record answers its `wrong_state` outcome, witnessed once per such command with a fresh identity.
  The generated Rust and Go seams gain `<WrongState>UnknownInstance` for it, served as `409` without
  a `payload`; models where the case cannot arise keep their generated bytes. (#113)
- `ess verify conform mutate`: a mutation audit over nine specification mutant classes against the
  built-in targets, writing `ess-mutation-report/1` (`ESS-MUTATE-001`/`003`). The TypeScript and Go
  conformance packages carry a seeded random-walk explorer over the IR model, bound to `spec_digest`
  through `ir.json`, with shrinking and a hard failure on unreached outcomes. (#114)
- A release note for 0.31–0.33 (`website/blog/2026-09-26-1200-a-secret-is-only-present.md`): the
  Entity Runtime lowering, `OBS-BIND-008` and acknowledged containers, and Secret presence. Without
  it the newest note trails 0.34.0 by four minors and `cargo xtask docs` refuses the tree.

### Changed

- `ess specify validate` compiles the authored scenarios `ess-inputs.yaml` lists and fails on their
  `ESS-AUTHOR-*` refusals, counting them in its summary; `ESS-COMMAND-018` refuses an invariant that
  reads a required field a `creates:` outcome leaves unset. The bundled examples set such fields. (#112)
- Synthesized suites assert the target state of every transition whose view projects `state`, run a
  multi-source transition from every source, give updates a value different from what the row holds,
  and probe numeric and timestamp guard boundaries on both sides. Committed suites gain scenarios;
  no format change. (#111)
- `ess generate --kind openapi|asyncapi` names every domain no component owns; `--strict` refuses. (#102)
- Go and TypeScript runners that write `ess-conformance-report/1` with a skipped scenario point once
  at report/2, which carries passed, failed and skipped counts; the guide says where they live. (#110)
- An unquoted `x == null` / `!= null` (and `~`, `Null`, `NULL`) is refused with `ESS-SPEC-017`,
  naming `defined(x)`; a quoted `"null"` is text. Ordering a `Duration` and an unquoted compact
  operand containing `&&` or `||` are refused. Artifacts written by 0.32.x that carry such literals
  must be regenerated. (#93)
- Text orders byte-wise in every evaluator; Timestamps order as instants wherever declared types are
  known. (#94)
- A create's omitted `Optional` input leaves its mapped field null in generated suites.

### Fixed

- The Go conformance runtime compares numbers by value whatever Go type carries them (`int`…`uint64`,
  `float32`, `float64`, `json.Number`), with Rust's exact semantics. (#101)
- The `ess-mutation-report/1` row of the formats reference sat above the page's front matter; it
  is in the change and conformance records table.

## [0.33.0] — 2026-09-26

### Added

- `ess verify bindings` reads `ess-observed-bindings/2`, whose optional `foreign_containers`
  acknowledges, per bound workload, a container or native sidecar the service does not build (a
  mesh proxy, a vendor agent) by `name` and nonempty `reason`. `OBS-BIND-008` counts it as
  accounted for instead of requiring a binding that would misstate it, and the report lists it
  under the binding's `acknowledged`, not as a binding. An acknowledged container running a
  binding's declared image or an implementation's artifact locator, or the same `@sha256:` digest
  under another repository or tag, or a container artifact's `identity` digest, violates
  `OBS-BIND-008`; tags alone are not compared. An
  acknowledgement naming no observed container or native sidecar leaves `OBS-BIND-008`
  `unknown`, naming it: the infrastructure model does not record plain init containers, so it
  may name one. One naming a bound container, a workload no binding binds, a duplicate or a
  blank reason is refused before collection. `ess-observed-bindings/1` is read unchanged,
  acknowledges nothing and keeps its binding digest; a `/1` document carrying the key, even as
  `[]`, is refused, and older readers refuse `/2`. The report is now `ess-observed-bindings-report/3`: it adds `acknowledged`, and a
  satisfied `OBS-BIND-008` no longer means every entry is bound.

### Security

- A full Kubernetes scan no longer writes a digest or length of any Secret value. It used to write
  each value's unsalted SHA-256 and exact byte length, so anyone holding the observation file could
  confirm a guess of a low-entropy secret such as `hunter2`. The scanner now writes
  `infra-observation/3`, where each Secret `data`/`stringData` value is `{"present": true}`: the
  key name and that a value exists. The observation reader refuses anything else beside the marker
  (`INFRA-SECRET-003`).
- Compiling any full observation with a Secret key, `infra-observation/1` included, writes
  `infra-ir/3`, whose Secret keys hold the same marker and nothing derived from the value. A
  legacy `/1` observation is still read; its digests are checked for shape and discarded. An IR
  without a Secret key keeps `infra-ir/1` and its bytes.
- A legacy `infra-ir/1` is read with its own digest checked and then returned with each Secret
  key reduced to presence, as `infra-ir/3`. `ess infra import kubernetes --path <legacy> --out`
  writes that IR/3, and every derived document — graph `source_digest`, drift `from`/`to`,
  the simulation snapshot, the projection `snapshot_digest` and `SUMMARY.md`, and the
  observed-bindings observation digest — names its model digest. None of them chains to the
  legacy file's own digest any more: that digest, computed over the unsalted Secret digests, would
  confirm a guessed value beside the IR/3 written from the same file.
- A Secret item in an observation, or a Secret block in an IR document, that does not read as its
  shape is refused with fixed text (`INFRA-OBJECT-001`, `INFRA-IR-003`). The refusal used to be
  the parser's message, which quotes the value it could not read, such as
  `invalid type: string "…"`.

### Changed

- `ess infra diff` writes `infra-drift/3` for full scans and no longer detects a rotated Secret
  value. For a Secret, `config_content_changed` names added and removed keys, and `changed_keys`
  is always empty, including between two legacy `infra-ir/1` documents, whose digests are
  dropped when they are read. An empty list therefore means "not known"
  where `infra-drift/1` meant "not rotated", hence the new version; `/2` stays the namespace
  topology profile. Detecting a rotation needs a record derived from the value, and an unsalted
  digest of a low-entropy secret is a guess oracle. Configmap content changes are detected as
  before.
- A lowering targets Entity Runtime `0.24.1`: `entity-core` moves from `0.23.0` and
  `ENTITY_RUNTIME_REVISION` names `4746bd7c`, the locked commit. The new `starts_with` and
  `ends_with` conditions are not emitted, so lowered definitions are unchanged apart from the
  target revision they name.

## [0.32.1] — 2026-09-25

### Changed

- `task check` runs `consumer-check` only when `CONSUMER_CHECKS=true`; it used to run it unless
  `SKIP_CONSUMER_CHECKS=true`. Feature-preservation accounting is parked: its consumers are this
  repository's own profiles, and at 0.31.0 it needed about 7,680 per-cell judgement decisions. It
  comes back when an external adopter pins a released `ess/N` and a change reaches them that
  conformance, `ess verify diff` or a format refusal did not catch. `task consumer-check` itself
  is unchanged.

### Fixed

- The wall-clock ratio test in `literal_representation_adversary_pass3` and the Firefox browser
  binaries run with their CI shard to themselves; a neighbouring test on the same runner made
  them fail on changes that did not touch them.

- The `README.md` that `ess verify conform synthesize --target go` writes wires the package into
  `package yourservice_test` importing `example.com/yourservice/essconform`, and says both stand
  for the adopter's own module. It named the test package and module of a project unrelated to
  the synthesized system.
- Generated files spell the grouped commands the CLI help and the agent skills use: the Go and
  TypeScript conformance packages (`README.md` and source headers) say `ess verify conform
  synthesize` and `aep plan artifact evidence`, the TypeScript headers name `--target typescript`
  rather than the nonexistent `--target ts`, a synthesized clap binary says `ess specify validate`,
  and the Kubernetes projection's `SUMMARY.md` says `ess generate project kubernetes`. Three
  refusal hints follow: `ess specify realization generate`, `ess generate release bundle` and
  `ess generate output recover`. The flat spellings still run.
- `ess verify conform synthesize --target ir`, `ess verify conform author` and
  `ess verify conform select` create the missing parent directories of their `--out` file, as the
  directory targets already did; `synthesize --out missing/suite.json` failed with
  `No such file or directory`. An existing ancestor that is a symlink or not a directory is still
  refused, and the destination file now passes the same checks as other named outputs.
- `ess specify validate` reports a declaration refused by its own checks once. A reference to it
  is no longer refused again as a reference to something undeclared: one bad payload source in a
  command gave four refusals, three of them saying the command did not exist (an actor's `may`, a
  component's `accepts`, and `missing_causation` for the transition only that command `moves:`).
  This holds for refused entities, commands, events, errors and components, wherever an actor,
  component, command outcome, binding or topology names them. A name nobody declared is still
  refused, and diagnostic codes and wording are unchanged.

## [0.32.0] — 2026-09-25

### Added

- `ess infra import openapi` imports OpenAPI 3.0 documents instead of refusing them at
  `/openapi`. Each schema is rewritten to its 3.1 form: boolean `exclusiveMinimum`/`exclusiveMaximum`
  fold into the numeric keyword, and `nullable: true` becomes the `null` union, whose `null` member
  is a `feature-unpreserved` gap at `…/nullable` because the interface has no null. A 3.0 construct
  with no faithful 3.1 form (`nullable` beside `$ref`, a boolean bound without its `minimum` or
  `maximum`) is refused at its own pointer. Swagger 2.0 is refused at `/swagger`.
- OpenAPI 3.1 `type: [<type>, "null"]` imports as `<type>` with the same `null` gap at `…/type`,
  so the 3.0 and 3.1 spellings of one meaning agree; it was refused as a type array. Other 3.1
  imports are byte-identical.
- `ess verify bindings` reports `OBS-BIND-008`: a container or native sidecar (`initContainers`
  with `restartPolicy: Always`) in a bound workload's template that no binding names is a
  violation naming it, and a binding may name a native sidecar. Plain init containers are not
  checked, and the detail says so. The report is now `ess-observed-bindings-report/2`. The input
  stays `ess-observed-bindings/1`, and its meaning widens: binding a workload claims it runs
  nothing else, so a document whose bound workload carries an unbound sidecar, which was
  satisfied, is now violated.
- The namespace-topology collector keeps `initContainers`, sanitized like containers, and writes
  the key even when a template has none. The infrastructure model records native sidecars in an
  optional `native_sidecars` field: absent when the observation did not record init containers,
  empty when it recorded none. Before 0.32.0 the field is written only for a native sidecar or an
  explicit `initContainers: []`; a missing key or a list of plain init containers only, and any IR
  without the field, leaves `OBS-BIND-008` `unknown` rather than satisfied, naming the producer
  version. Every such document keeps the bytes and digest ESS 0.31.0 computed for it.
- `task infra-acceptance` accepts one generated service placement against a disposable k3d
  cluster it creates and deletes: live observation, a projection produced twice and compared,
  three sensitivity cases, a Secret redaction check on every written byte, and verified teardown.
  It needs Docker and stays out of `task check`.

### Fixed

- `--path` and `--spec` help no longer calls the `system.yaml` directory layout "legacy". It is a
  supported layout and the one a first specification starts from; the reference page on directory
  input says so too.
- `ess verify conform synthesize` orders two `Timestamp` values by the RFC 3339 instant they name
  (`+01:00` and `Z` spellings included), in a guard over two fields or against an instant
  literal. It refused every such guard with "no declared scale contains both values".
- `ess specify validate` refuses what synthesize cannot decide, with the same reading in both:
  a bare word on the right-hand side that names a declared field (`ends_at > starts_at` compares
  against the text `"starts_at"`) is refused and the message names the working spelling
  (`window.ends_at > window.starts_at`); ordering a `Timestamp` against text that is not an
  instant is refused. A bare word that is a variant of the compared enum is unchanged.

## [0.31.0] — 2026-09-25

### Added

- `ess-entity-runtime` projects an admitted service contract into validated Entity Runtime
  definitions and typed host binding obligations. It preserves conditional outcome selection,
  exact values and event order, and makes omitted operation-field actions explicit without
  executing a service or choosing the host's policy.
  Subject-field, state-change and external conditions lower to ER predicates; an operation
  that clears a field and a preserve that returns no response are refused by name
  (`ClearedValueUnsupported`, `SilentPreserveUnsupported`).
  A lowering targets Entity Runtime `0.23.0`: `ENTITY_RUNTIME_REVISION` is the locked
  `entity-core` commit, and a test refuses a lock file that names another.
- `ess-service-contract` extracts a borrowed service contract for an exact component and
  synthesis plan, preserving selected compiler values, contextual capabilities, obligations,
  refusals and their original order.
- A release note for 0.28–0.30 (`website/blog/2026-09-25-1200-what-a-retry-returns.md`): subject
  history in `ess/6`, retried results in `ess/7`, and the plugin's one release here. Without it the
  newest note trails 0.31.0 by four minors and `cargo xtask docs` refuses the tree.

### Removed

- **Breaking:** `ess skill` and the agent plugin in `plugins/ess/`, with both marketplace files
  (`ess@ess`), the `build.rs` that embedded the skills and `cargo xtask plugin check`. The plugin
  lives in `beyond10x/agentplugins` with every other Beyond10x plugin (`ess@b10x`, skills
  `ess:init`, `ess:specifying`, `ess:retrofitting`, `ess:testing-conformance`, `ess:upgrade`);
  its `b10x` CLI installs this binary prebuilt or with `cargo` and migrates an `ess@ess` install.
  `ess --help` lists the four areas and nothing else.

## [0.30.0] — 2026-09-23

### Added

- The ESS agent plugin lives in this repository. `plugins/ess/` carries the skills `ess` (front
  door), `specify`, `coverage` and `retrofit`, and the Claude agents `author`, `retrofitter` and
  `conformance`. `.claude-plugin/marketplace.json` and `.agents/plugins/marketplace.json` serve it
  as `ess@ess` for Claude Code and Codex. `specify` and `coverage` move from the `ess-specify`
  plugin in `beyond10x/agentplugins`.
- `ess skill [<path>]` prints the skills and agents embedded in the binary: the front door and an
  index with no path, one file with a path, the index as JSON with `--json`. An unknown path exits
  `2` and lists the valid ones. `ess --help` lists `skill` after the four areas.
- `cargo xtask plugin check`, run by `cargo xtask release verify`, refuses a plugin manifest whose
  version differs from the workspace, a marketplace under another identity, a skill named unlike
  its folder, and an agent wrapper that names no existing skill.

## [0.29.0] — 2026-09-22

### Added

- Source `ess/7` declares command-local `replays`: a retry returns the originating
  success's typed result and preserves its original subject. An effect-free named
  error can cover the remaining finite subject states. Ordinary `wrong_state`
  witnesses in this source version observe the complete subject and reject every
  direct event. Earlier source contracts and generated bytes remain unchanged.
- Conformance suites `12` and `13` capture actual original results, input, actor
  and identity before an unforced retry. Rust and generated Go compare exact
  typed responses and fresh complete subject observations. Native adapters retain
  exact integers; JSON adapters must preserve declared Integer values before
  observation or refuse. Decimal/Binary64 response positions remain unsupported.
  TypeScript/browser readers refuse these suite envelopes before callbacks.
- Complete snapshots carry a finite typed row descriptor and validate both
  observations before comparison. Missing required fields cannot pass as an
  unchanged partial row. Replay synthesis checks the retry's own eligibility
  against the original input and post-command subject; unavailable immediate
  witnesses receive a named refusal.
- Native Rust/Go outcomes retain the typed response even without an event mapping.
  Documentation, OpenAPI, AsyncAPI and the compiled graph expose the replay
  relation; `ess-diff/6` records replay origins and complete-refusal observation
  changes. The generated source schema includes the new declaration.

The generated witness covers an immediate retry. Persistence, restart, later-head
retries and absence of physical writes remain adopter-owned acceptance.

## [0.28.0] — 2026-09-21

### Added

- `ess/6` models input eligibility beside an independently arranged external cause,
  and bounded enum subject history with explicit silent preservation. Conformance synthesis
  observes history separately from lifecycle and keeps same-state histories distinct.
  Suite formats 10/11 add no-error assertions and actual subject snapshots; the Rust, Go and
  TypeScript runners reject missing/duplicate subjects and changed values. Legacy documents
  retain their formats and reject the new vocabulary. The published source schema is regenerated.

- **`website/docs/reference/spec-versions.md` — what each format version number changed.**
  Eleven format families have been revised past their first version, and `ess/5` is the fifth
  number in one of them: nothing public said what any of them meant. The page carries one row per version, the release that introduced
  it, and what an older reader does with a newer document. Two facts a reader would otherwise
  hunt for: `ess/3` and `ess/4` both arrived in 0.23.0, and `ess-conformance/6` through `/9` did
  too, so a build advertising `SUPPORTED_SUITE_FORMATS = [1..9]` is not the record of nine
  releases.

- **`WHATS-CHANGED.md`, rendered from `changes/*.yaml` by `cargo xtask whats-changed`.**
  `CHANGELOG.md` records every change at the level the change was made, which is 1466 lines and
  the wrong record for somebody deciding whether a release is worth adopting. The fragments
  already carry that judgement — a title, a summary, a kind and an impact — and until now they
  were write-only from this repository's side: nothing here read them and nothing here checked
  them.

- **`beyond10x.github.io/ess/` serves this repository's own documentation site again.**
  `/ess/` has answered with a redirect to the unified site since the migration. The unified site
  renders `docs/**/*.md`, `blog/*.md` and `static/**`, so the browser lab, the landing page and
  the per-release index had no public address, and `docs/examples/specification-to-contracts.md`
  is excluded from the bundle outright because its MDX imports a React component.

  `pages.yml` already built the site on every push to `main`; it now also uploads it as an
  ordinary artifact. The generated `.github/workflows/b10x-docs-site.yml` fires when that build
  finishes and hands `beyond10x/website` the artifact of that exact run, which deploys it. A
  documentation change reaches `/ess/` when it reaches `main`, with no dispatch and no wait on the
  organization's publication cycle. This repository still deploys nothing itself and holds no App
  credentials, and `.github/workflows/b10x-docs-pages.yml` is gone, because one Pages deployment
  answers `/ess/` and two callers would race for it.

  The nineteen documents that both sites render carry `<link rel="canonical">` at their
  `/docs/ess/` address. `/ess/lab`, `/ess/releases` and the worked example, which the unified site
  does not carry, stay canonical to themselves.

- **Six release notes, for the nineteen minors that had none.** `/ess/releases` stopped at 0.7.1
  on 21 August; 0.8.0 through 0.27.0 went unwritten. One note per release would have been nineteen
  pieces, several about a release whose only content is a fix, so the catch-up is thematic: a
  deployment described (0.8–0.9), the claims a generated scenario could not make (0.10–0.11), four
  areas and a command line (0.12–0.14), the scenarios an author writes (0.16–0.18), a pass over
  nothing (0.19–0.21), and the names nobody may invent (0.22–0.27). `/changes/` keeps the
  per-release record; these say what the releases were for.

- **`cargo xtask docs` refuses release notes that have stopped.** The newest note's `release_tag`
  may trail the newest release by at most `BLOG_LAG` minors, three today. Not one note per release,
  because a gate that fires on a release nobody wanted to write about is a gate somebody silences —
  but nineteen is not a gap, it is a stop, and nothing noticed.

- **`cargo xtask docs`, a checker for the release claims the public documents make.**
  `where-this-stands.md` carries one generated block and the block was current at every release;
  everything a person wrote beside it had drifted five releases. The lane reads the three
  `SUPPORTED_*` constants and `CHANGELOG.md` and refuses three things: a supported format version
  with no recorded release, a supported version named in neither reference page, and a document
  that calls a released format unreleased. It also refuses an install walkthrough that names a
  version other than the newest release. It joins `projection-check`.

- **Seven `changes/*.yaml` entries**, for 0.20.0, 0.21.0, 0.22.0, 0.23.0, 0.25.0, 0.26.0 and
  0.27.0. Atlas publishes that directory as the organization's change feed, so those seven
  releases were ones nobody outside this repository heard about.

### Changed

- **`cargo xtask release status` checks two more things**, in the same shape and the same report.
  A pushed tag must have a dated `CHANGELOG.md` section — `release notes` renders a release body
  from that section, so a tag without one can be neither published nor backfilled, and until now
  the section was verified for the workspace version alone. And every minor release must have a
  `changes/*.yaml` entry, with the one exemption named in source and the reason stated. The
  command now reports every class of defect it found rather than stopping at the first, because
  stopping at the first is how four versions reached this state unnoticed.

- `cargo xtask whats-changed --check` joins `projection-check`, so a fragment edited without
  re-rendering fails the gate. It also enforces the 360-character `summary` bound that the public
  Docs System validator applies — a bound this repository could not see before, and which refused
  `changes/source-driven-realization-0.19.0.yaml` after its documentation bundle had already been
  built.

### Fixed

- **The published documents said `ess/2`, `ess/3`, `ess/4`, `ess-diff/3`, `ess-diff/4`,
  `ess-conformance/6`–`/9`, `ess-scenario/2` and `ess-target-failure/3` were unreleased.** They
  shipped in 0.20.0 and 0.23.0. Twenty-nine sentences across six pages carried the word; every one
  now names the release that introduced the thing it describes. The same held for the
  `ess-inputs.yaml` manifest, generated-output ownership, the output-management commands and
  `ess verify bindings`, all 0.21.0, and for suite/5, the original-byte carrier and paired replay,
  also 0.21.0.

- **`ess/5` and `ess-diff/5` were supported and documented nowhere.** `reference/formats.md`
  stopped at `ess/4` and `ess-diff/4`; `guides/write-a-specification.md` had no section on a
  variant carrying its own wire spelling. Both formats now have rows, and the authoring guide has
  the section.

- **The install walkthrough downloaded 0.13.2**, fourteen minors behind. `getting-started.md`,
  `examples/specification-to-contracts.md` and `guides/write-a-specification.md` all named it as
  the current tag.

- **`status/where-this-stands.md` reported 0.22.1 as the latest release.** It reports 0.27.0 and
  its assets, dated 20 September 2026.

- Every published document declares a `sidebar_position`. The unified site generates its sidebar
  from the directory tree and cannot see `website/sidebars.ts`, so the order a reader met there
  was alphabetical rather than the authored one.

- Three version tags existed only in one clone and were never pushed: `0.3.0`, `0.5.0` and
  `0.15.0`. `task release-status` reads `git ls-remote`, so it never saw them, and the earlier
  note calling them "pushed tags with no release" was wrong about why. They are deleted locally;
  their commits are on `origin/main` and their changelog sections stand as the record. The code
  each names shipped in 0.4.0, 0.5.1 and 0.16.0.

- **Four releases that promised a download and carried none now carry one.** `0.1.1`, `0.2.0`,
  `0.2.1` and `0.4.0` predate the packaging job, which arrived in 0.6.0, so each had a release
  body and no archives. A `workflow_dispatch` backfill gated and packaged each tree at its own
  commit; every one now carries the four archives and `SHA256SUMS`.

### Known

- **Three trees cannot pass today's gate, so three backfills failed.** The release workflow's
  dispatch path runs the current `ci.yml` against the tagged source, and current is not what
  September's source was written against.

  | Tag | Run | What refused |
  |---|---|---|
  | 0.1.0 | 35512364896 | `task site-lab`, exit 200 — the browser lab at 2026-09-01 source |
  | 0.21.0 | 35511832399 | `consumer_coverage::metadata::tests::current_compiled_provider_executes_one_guard_and_binds_its_opaque_proof_to_this_run` |
  | 0.22.0 | 35512351961 | five cases in `consumer_coverage::enforce::metadata_tests` |

  `0.1.0` and `0.22.0` keep a published release with no archives; `0.21.0` keeps a tag with no
  release. None of the three tags is touched — deleting a tag that has been public for weeks
  breaks whatever pins it, to tidy a report. `0.21.0` is named in `WITHOUT_RELEASE` in
  `crates/edge/ess-xtask/src/main.rs` with that reason, so `release status` reports it as
  exempted rather than as an open defect.

- **`0.17.0`'s section says "The release workflow for it produced no assets" and that is no
  longer true** — the release carries all five. The rest of that section stands: the tag holds
  one of the two features written under it, and both first ship in 0.18.0.

- `0.17.0` is the one minor with no `changes/*.yaml` entry, named in `WITHOUT_FRAGMENT` with the
  reason. Its two features are recorded under 0.18.0, which is where they shipped.

## [0.27.0] — 2026-09-20

### Added

- **An enum variant carries its own wire spelling.** `TypeBody::Enum` carried `Vec<String>`, so
  `Naming` was reachable from a domain, a command, an event, an error, a view and a field, and not
  from a variant. A variant whose wire form is not derivable from its name could not be declared at
  all. A variant is now authored either as a bare name or as a mapping that also carries `wire`,
  `display`, `summary` and `code`:

  ```yaml
  variants:
    - name: Stop
      wire: ""
    - Flag
  ```

  The case that asked for it is one command over several route shapes, where one variant's path
  suffix is empty and the others are not; without a declared spelling the alternatives were
  splitting the command to satisfy a path, or writing the table again in every target. An authored
  empty string is a wire spelling rather than an absent one, because that variant is the route with
  no suffix. `docs/design/enum-variant-wire-names.md` states the shape.

- **Specification format `ess/5`.** A variant that declares naming under `ess/1` … `ess/4` is
  refused with `unsupported_format_version` at `types.<type>.variants.<variant>`. A bare variant
  list is admitted by every format, and a variant that declares nothing serializes back as a bare
  name, so every specification and IR document written before this keeps its bytes.

- **Delta format `ess-diff/5`, and three cases on `TypeChange`** — `VariantWireNameChanged`,
  `VariantDisplayNameChanged` and `VariantSummaryChanged`. A variant's own name does not move when
  its wire spelling does, so the variant set and the variant order both said nothing and the
  comparison returned an empty delta for a change a deployed consumer breaks on. A delta carrying
  one of the three is refused by a reader of `ess-diff/1` … `ess-diff/4`.

### Changed

- A generated JSON Schema enumerates an enum's wire spellings rather than its variant names. For a
  variant that declares no naming the two are the same string, so no existing model moves. The CLI
  contract keeps the authored names, which are what an operator types.

- The workspace's internal dependency requirements move from `0.26.0` to `0.27.0`. A minor bump
  invalidates a caret requirement, so all 20 `workspace.dependencies` entries move with the
  workspace version. `fuzz/Cargo.lock` is its own workspace and moves with them.

### Known

- A variant name is still not checked against a spelling pattern on the way in, as it never has
  been. The published schema therefore declares none for either authored form, so an author's
  editor cannot refuse a document this repository assembles.

- `task consumer-check` is red, for two reasons, and `ci.yml:89` runs the gate with
  `SKIP_CONSUMER_CHECKS=true`, so it gates neither CI nor this release. The lane reports both in one
  refusal:

  ```
  extraction/classification refused: unclassified concrete consumer entry
  ess_cli::bin(ess)::enum::SuiteTarget/variant/Typescript; finite review required;
  accounting diagnostics: {"SchemaDocumentMetadata":0,"details":"unknown claimed model
  wire:RawSpecFile#/definitions/NamedType/oneOf/2/properties/variants/items/type",
  "format":"ess-consumer-accounting/1","no_cells_admitted":true,
  "status":"PROVISIONAL_ACCOUNTING_REFUSAL"}
  ```

  The unclassified `SuiteTarget/variant/Typescript` arrived with the `origin/main` merge `7bf315a9`
  (PR 47) and is untouched here — `SuiteTarget` at `crates/edge/ess-cli/src/main.rs:601` held only
  `Ir` and `Go` at 0.26.0. The unknown claimed model is this release's: `variants` became an `anyOf`
  of a bare name and a mapping, so `.../variants/items/type` no longer exists and
  `crates/edge/ess-xtask/src/consumer_coverage/reviewed-candidates.json` still claims it. That file
  is a reviewed artifact — `cargo xtask consumer-extract` writes a fresh `UNACCEPTED` checkpoint
  elsewhere and never rewrites it (`consumer_coverage/mod.rs:47-133`), and `preservation.rs:15`
  only reads it — so retiring the claim is a finite review, not a regeneration, and is not done
  here.

## [0.26.1] — 2026-09-17

### Fixed

- **An optional leaf may be absent or null, and both runners now say so.** The synthesizer wrote
  `"optional": true` on every leaf it walked an `Optional` through, the scenario document carried it,
  the Go format validator admitted the key and the canonicalizer defaulted it — and the struct
  `encoding/json` unmarshals into never NAMED it. The flag was discarded in silence at the last step,
  so a declared-optional path could not be satisfied by absence or by an explicit null.

  The same defect sat one level up in the Rust runner, which is what made this more than a one-line
  fix: a null on the PATH read as blocked, a hard failure regardless of `optional`, so
  `Optional<Struct>` published as null was unsatisfiable in both lanes. Of the 84 optional leaves in
  the shape that exposed this, 82 are nested under an optional struct at depth 3-5 — repairing only
  the Go struct would have left the two lanes disagreeing on all 82.

  Optional means "may be absent", NOT "unchecked", and that is the case a careless repair breaks. Ten
  cases are pinned side by side against the pre-change and post-change runtime, and the load-bearing
  ones are the failures: present-and-wrong with optional still fails, a wrong leaf inside an optional
  struct that WAS sent still fails, and a scalar where a struct is declared still fails — now named
  as blocked rather than mis-reported as absent. Required behaviour is unchanged.

  Measured on an adopter's suite: 163 shape-bearing steps, 326 optional leaves concentrated in 15 of
  them. Before, 15 of 163 steps were unsatisfiable as written. After, none.

  No committed suite drifts, because the synthesizer was not touched — one of them already carried
  two `"optional": true` leaves the Go runtime was discarding.

### Known

- The Go runtime does not check an `enum` leaf at all: `holds()` skips everything where the leaf is
  not a primitive, so a declared enum admits a string outside the enum, a number or a boolean. The
  Rust runner, the Rust admitter and the browser admitter all check membership; only the runner an
  adopter executes does not. Measured at 72 of 591 leaves in one adopter's suite. Same shape of bug
  one type along, and it has its own change.

### Added

- **A conformance suite can be emitted as a TypeScript test package.** `ess verify conform
  synthesize --target typescript --out <dir>` writes the runner, the predicate evaluator, the
  response decoder, the reading accessor and the coordinate reader as an ESM package `node --test`
  runs, beside `suite.json`, a `package.json`, a `tsconfig.json` and a README. An adopter whose
  server is Go and whose client SDK is TypeScript could hold the server to a specification through
  `--target go` and could hold the client to nothing; the client is the half an integrator writes
  against.

  **Spelled in full, not `ts`.** This binary already calls the language `typescript` in three other
  `--target` values — `ess generate types`, `ess normalize generate` and `ess schema types-bundle`.

  Every place TypeScript and Go could not be the same is a difference of mechanism and none is a
  difference of verdict; the runtime lists all five with its reasons. `ErrUnsupported` is a sentinel
  `Error` whose wrapping survives because `isUnsupported` walks the `cause` chain. The four optional
  capabilities are discovered by method presence, an interface being erased at run time. Every
  `Target` method may return a promise. A JSON number is carried as `JsonNumber` holding its own
  digits, because `JSON.parse` collapses 9007199254740993 onto 9007199254740992 and the two runtimes
  would then admit different lineages. Object keys sort by UTF-8 bytes, which is where Go and
  JavaScript disagree above the basic plane.

  The package's own 201 cases run in the repository gate, their formatting is checked against the
  committed configuration, and both the emitted package and the repository's sources are
  typechecked against Node's declarations — a `--noCheck` standing in for a typecheck is how the
  emitted `tsconfig.json` first shipped without `types: ["node"]`.

- **A generated scenario that creates an owned entity now creates its owner first.** `owns` says the
  far side does not stand on its own, and synthesis was not reading that: a `creates:` subject was
  taken to need nothing arranged, so every generated scenario reaching an owned row invented an
  owner id and handed it to the implementation. On an adopter's model — `Agent owns AgentDraft` —
  that was fifteen scenarios reporting `unsupported`, which is not a failure and not a pass but **no
  information about the implementation**, produced by a suite asking a question with no answer.

  The arrangement recurses (a three-deep chain is three commands) and stops at each owner's
  **initial** state: the relation says the owner must exist and says nothing about the state it must
  be in. The link from the relation to the input that names the owner is the creating branch's
  `sets:`, and nothing else — matching on a shared field name, or on the one input typed as the
  owner's identity, is a guess that does not fail loudly but points a scenario at somebody else's
  row. A model closes the gap with one line: `sets: {account_id: input.account_id}`.

  **Four ways there is no owner to arrange, and every one falls back to the suite as it was rather
  than refusing**: nothing owns the entity (a root is not an error); `sets:` does not determine the
  carrying field; nothing creates the owner — which is `examples/billing/`, where `Account` owns
  `Invoice` and no command brings an account into existence; and an ownership cycle, guarded by the
  chain of entities being arranged rather than by a depth count. Refusing instead would have deleted
  every billing invoice scenario, and those scenarios pass.

  `EssIr::owner_of` is the lookup, beside `relations_carried_by` and deliberately narrower than it:
  a `references` is a link the far side outlives, so it is not something a row's existence depends
  on. Design: `docs/design/owned-subject-arrangement.md`.

- **A `sets:` field filled from an input that names an arranged row is now asserted as that
  reference.** `settled` kept a source only where the invocation supplied a literal, so exactly the
  field carrying an owner was dropped and nothing was said about it. A suite now asserts that the
  new row holds the id of the owner *this scenario created* — a value neither the suite nor the
  specification can spell, and the assertion an implementation that files the row under a different
  owner fails.

- **A branch may say it is the FIRST report of the state it moves to: `when_state_changes: <bool>`.**
  A `when:` guard is a predicate over the input, so a push that re-reports a state the entity already
  holds was indistinguishable from the push that first put it there. The new key is conjunctive with
  `when:`, admitted only on an outcome that declares `moves:`, and it names no state — the held states
  it admits are that transition's own `from` set partitioned by whether each state is the arrival
  state, computed rather than authored. `true` admits the states the move moves away from; `false`
  admits the arrival state itself, a restatement of what is held. An empty side is refused as an
  unreachable branch. Compiled to `ResolvedCondition::StateChange`, carrying the partition so a
  consumer does not re-implement the rule beside every generator that asks. Requires `ess/4`.
  Design: `docs/design/state-change-outcome-guards.md`, including the five spellings rejected.

### Fixed

- **A browser that becomes ready late no longer carries the leftover startup budget as its call
  timeout.** `reach_bidi` clamps the upgrade socket to what is LEFT of the startup deadline, so that
  one connect iteration cannot overrun that deadline by its own length — it did, by 20s, which is
  why the clamp exists. But that socket becomes `Browser::stream` and is the browser's transport for
  its whole life, so the clamp decided how long every later `session.new`, `open`, `evaluate` and
  `receive` had.

  A stand-in ready at 2.700s of a 3.000s deadline therefore served its first call with 300ms and
  died in `receive` with a bare `WouldBlock` — no stage, no measured startup, no `firefox.stderr`.
  The same browser ready at 0.050s passed the same call in 0.85s. The harm scales with slowness,
  which is the one condition a loaded CI runner guarantees, and it reached CI as a `Gate` failure in
  `coverage_browser` whose test took 37.64s where the same target takes under 5s locally.

  The socket's read and write timeouts are restored to `SESSION_TIMEOUT` on the successful return,
  so a call's budget is a property of the SESSION rather than a leftover of the start. 20s is what
  this transport had before the clamp was introduced.
  `tests/browser_startup_slow_serve_boundary.rs`'s
  `a_browser_that_became_ready_late_does_not_inherit_the_leftover_deadline_as_its_call_timeout` was
  written by the wave-24 adversary and left `#[ignore]`d against this story; it is no longer ignored
  and is the case that fails if the restore is removed.

- **A `sets:` literal is now type-checked, and one whose text spells a value of the target's
  primitive is asserted rather than silently dropped.** Three defects in one path, found by reading
  it end to end:
  - `ess-domain` never checked a `sets:` literal at all. The comment claimed it "is checked where a
    payload literal is"; `check_payload_literal` was only ever called from the payload path. So
    `paused: "false"` over a `Boolean` compiled with no diagnostic.
  - synthesis then dropped every literal — `settled()` handled `Cleared` and `InputField` and fell
    through the rest — so the field was neither checked nor asserted. A branch that declared
    `campaign_id: ""` produced a suite that said nothing about it.
  - the first repair overshot: type-checking alone refused 52 literals in an adopter's model with no
    valid spelling available, since an unquoted `false` is not a literal source. Admitting text that
    spells a value of the primitive — `"true"`/`"false"` for `Boolean`, canonical decimal for
    `Integer` — turns those 52 refusals into 52 asserted fields. `"perhaps"` over a `Boolean` still
    refuses, and the diagnostic now says what IS accepted.

  The admitted spellings are read from one place: `ess-conformance`'s own setup reader, extracted so
  both crates share it. A non-canonical integer (`007`, `+7`) is refused at authoring time rather
  than reshaped. `Decimal` and `Binary64` still abstain deliberately — admitting a spelling without
  the reader that sends it is how two crates come apart.

  Measured on an adopter's suite: 130 view-assertion fields now carry a Boolean literal, 7 a numeric
  one, and 13 the empty string, where all 150 previously carried nothing.

- **An arrangement step no longer leaves an earlier step's value asserted.** `arrange()` extended
  `settled` without the invalidation `run()` applies, at both its accumulation sites. Where a later
  step wrote a literal synthesis could not spell, the suite kept demanding the earlier step's value —
  and because a Boolean witness base is `true` while the branch wrote `false`, the stale claim was
  the NEGATION of the specification's final write, not merely unproven. A test carrying it could only
  pass against an implementation that ignored the branch. The rule now lives in one `absorb`
  function called at all three sites, because it had to hold at all three and was written at one.

## [0.26.0] — 2026-09-16

### Added

- **A branch may say the field it owns holds nothing: `sets: {field: {cleared: true}}`.** `sets:`
  admitted `input.<field>` or a literal, and neither can say "absent". The three ways to write it
  before this, measured on an adopter's model:

  | written | what happened |
  |---|---|
  | nothing | the field kept what an earlier act determined, so the suite required the old value |
  | `metrics: none` | compiled, then dropped by synthesis — a literal is not read as the field's type |
  | `lane_id: ""` | an empty string, which is a different reading from absent, and impossible for a struct |

  The first cost that adopter a red scenario in one run of three: its `dispose` branch clears a lead
  and an asynchronous backend read sometimes put it back before the assertion.

  Two rules, and each is about a place rather than a value. The field's type must be `Optional<…>` —
  a required field cannot hold nothing, and a specification saying it can is wrong rather than
  surprising. And it is an **entity** source: refused on an event payload, because an event field the
  emitter does not determine is one the outcome does not list, which is what `PayloadSource` already
  calls undetermined.

  Synthesis **asserts** it rather than abstaining: the scenario reads the view and requires the field
  empty, so a target that leaves the old value fails. That is the difference from every other source
  this could have been modelled as.

### Fixed

- **A suite required a field at the value an earlier act supplied, after a later act overwrote it.**
  Synthesis accumulates what each invoked branch leaves in the entity's fields, and it abstains on
  two sources it cannot read as a value — a literal, and a field crossing a declared conversion.
  Abstaining is a statement about *that* act; the older determination was left standing, which turned
  it into a claim about the row, and the opposite claim.

  Measured on an adopter's model: a `leave` branch writing `campaign_id: ""` produced a suite whose
  view assertion went on requiring the campaign id the creating act had supplied. Two scenarios
  failed against an implementation that cleared the field exactly as the specification said to, and
  nothing in either document said why. A branch that writes a field now drops any earlier
  determination of it, whether or not it determines a value in its place.

  What is still unsaid, and is a construct rather than a defect: a branch that *clears* an
  `Optional` field has no spelling. `sets:` admits `input.<field>` or a literal, so "this branch
  leaves nothing here" can only be written as a literal the reader must not believe. Filed as
  `story:a-branch-may-clear-the-field-it-owns`.

- **A skipped scenario says why.** The emitted Go runtime discarded the target's own error on
  `ErrUnsupported` and printed only the construct's name, so three different causes rendered
  identically. Measured on an adopter's run: **41 skips, three distinct reasons, one message** — and
  the only way to learn anything was to patch the generated file, which an adopter did four times in
  one day before this landed. All four call sites now include the error: `execute_command`, both
  view reads and the binding invocation.

  The Rust runner never had this defect — it carries a `Diagnostic` (`report.rs:487-493`). This was
  the Go emitter alone, and the asymmetry is why it went unnoticed.

  The **report** still carries `<status> <id>` and no reason. It cannot carry one without a new
  field: `failed_scenarios` is a list of strings and `evidence.rs:99-104` reads everything after the
  first space as the scenario identity, so appending a reason would corrupt that field for every
  reader. Filed as `story:a-report-says-why-a-scenario-was-skipped` rather than forced into a format

- **A filtered run published a report claiming the scenarios it never ran had passed.** `-run` skips
  a subtest's body, so its status kept the optimistic default set before `t.Run` and report/1
  recorded it anyway. Measured on an adopter's suite/4: **one** selected scenario, `go test` exit
  **0**, and a document asserting `"status": "passed"`, `"scenarios_total": 112`,
  `"scenarios_failed": 0` — with the 61 that normally skip counted as passes. That is the document an
  adopter's own instructions say to trust *instead of* the exit code.

  Both formats now refuse a run that did not reach every scenario the suite holds, and say what is
  missing and what to do:

      report/1 refused: incomplete execution: 1 of 99 scenarios reached a conclusion, so this
      run cannot say what the other 98 came to. A `-run` filter is the usual cause — drop it to
      publish a document, or unset ESS_REPORT_OUT to filter without publishing one

  report/2 already refused, via `countDocument`, but said only "selected subtests omitted or did not
  terminate" — neither the counts nor the remedy. Both now share one check.

  Filtering without asking for a document is unaffected: no `ESS_REPORT_OUT`, no document, nothing to
  be wrong. An unfiltered run is unchanged — verified on the same consumer: `inconclusive`, 99 total,
  59 not passed.
  with no room for it.

## [0.25.0] — 2026-09-16

### Added

- `naming: { code: … }` names the identifier a code emitter spells a declaration as. A
  target with no dotted type names flattens a qualified name to one identifier, so an
  entity's derived `X.State` and an authored view `XState` both want to be `XState`.
  One of them has to move, and this is the author saying which — because the author
  knows which name carries meaning and an emitter does not. Optional and serialising
  out when unset, so every document that does not use it compiles to the bytes it
  always did; the source format stays `ess/4`, and a build older than this one refuses
  a document that uses the key, because `Naming` is `deny_unknown_fields`. Only code
  emitters read it: wire names, document schemas and the qualified name are untouched,
  so setting one cannot break a deployed consumer.

### Fixed

- A legal specification could not be emitted for `rust` or `web`. Since 0.19.0, which
  added the workspace feasibility check, an authored declaration whose flattened
  identifier equals a derived one refused the entire workspace — including a view
  named for the entity whose lifecycle it projects, which is an ordinary thing to
  write. `--target go` emitted the same workspace, so the model was legal, compiled,
  and unemittable by two of three targets. Measured on a released model: five
  collisions, all of the form `X.State` against an authored `XState`.

  The refusal stays, because a collision an emitter silently repaired would be worse,
  and it now names the remedy rather than only the symptom.

- `go` repaired that collision backwards. `allocate_names`' own doc comment states the
  rule — "a declared type's name comes from the specification and a derived one is this
  emitter's to move" — and `allocate_declared` swept `ir.types()` first, where an
  entity's derived state enum is filed alongside authored types. `X.State` sorts before
  `XState`, so the derived enum took the identifier and the **author's** declaration was
  renamed `XState_`, silently, with no test covering it. Authored names are now reserved
  before derived ones.

- `rust`'s entity-snapshot allocation did not reserve the lifecycle enum's name. It
  reserved `XData`, `AnyX` and `x_state` but not `XState`, so a snapshot fallback was
  free to choose a name the state enum already held. Found while fixing the above; no
  committed specification reaches it.

  No generated bytes change for any specification that does not collide.

## [0.24.0] — 2026-09-13

### Added

- `settings:` on a component states each configuration input once, with a type drawn
  from the specification's own `types:`. `ess specify runtime compile` derives the
  `ess-runtime/1` config and secret slots from that declaration — the environment
  variable upper-snake-cased from the setting name, the kind from the setting's type
  and any literal — and refuses a runtime document that hand-authors a slot for a
  component that declares settings, or two declarations that would bind one
  environment variable twice in one container, naming the settings and the components.
  A setting states absence with `Optional<…>` and with nothing else: a secret typed
  `Optional<…>`, and a setting typed by a name whose representation is `Optional<…>`,
  are refused where they are written. The key is optional and serialises out when
  unset, so every document that does not use it compiles to the bytes it always did;
  the source format stays `ess/4`, and a build older than 0.24.0 refuses a document
  that uses the key, because a component's fields are `deny_unknown_fields`.
- `ess conform run --target interpreted` is selectable beside `billing` and
  `oracle-fixture`. The target decides nothing yet: every method refuses with
  `TargetError::unsupported`, so every scenario returns one unsatisfied obligation and
  the run fails rather than errors. It is the seam the model-driven interpretation
  epic fills.
- The ESS toolchain is specified in ESS, under `models/toolchain`, and its enums are
  gated against the source they describe.

### Fixed

- A command name declared twice is refused even when the first of the two declarations
  has an error of its own. Before, a first declaration that failed its own `try_from`
  never reached the name check, so the second silently took the name and the author
  was told about one error instead of two.
- Every literal a document writes is checked, however deep. A literal inside an
  `Optional<…>` of a type whose ring is broken is owned by one pass rather than
  falling between two.
- `uniqueItems` is decided the same way wherever `schema-contract` validates.
- A refusal about a closed enum names the enum it is about and cites the file that
  holds it.

## [0.23.0] — 2026-09-11

### Added

- Source `ess/4` declares error wire names without merging semantic error identities.
  Native HTTP responses honor explicit codes and preserve the qualified-name fallback.
- Typed command response fields can fill emitted event payloads through explicit
  response mappings. Source/4 requires complete payload ownership, including explicit
  generated fields; ordinary suite/8 and coverage suite/9 compare actual returned values.
  New error and response deltas use `ess-diff/4`.

- Authored `ess-scenario/2` setup establishes typed, isolated backend entity rows
  for subsequent real view assertions. The optional Rust/Go adapter capability
  uses suite/6 or coverage suite/7 with explicit report/2.
- `when_subject_state` in `ess/3` combines a declared held lifecycle state with
  input guards. Shared bounded coverage and actual identity/state view assertions
  distinguish equal input applied to different existing states.
- Fresh conformance synthesis accepts `--compact`; ordered compact JSON plus one
  newline preserves decoded meaning and retains its own exact suite-byte identity.
- Opt-in `ess/3` binding accessors read two or three declared field segments from
  event envelopes. Struct/newtype traversal, Optional and union availability, and
  whole terminal values have bounded typed plans shared by native Rust and Go.
  Computed mappings and implicit session context remain unsupported.
- Accessor observations use ordinary conformance suite/6 or declared-coverage suite/7
  with explicit report/2 execution. Ambiguous nested-Optional observations and
  conversions without a mechanical observation rule retain capability refusals.
  Existing source/1-/2 and conformance/4-/5 behavior stays unchanged.
- Complete target failures for accessor models use `ess-target-failure/3`, including
  the new `accessor-resource` cause. Legacy models retain their existing failure
  formats and bytes.
- Binding-local ordered selection adds first-match, occurrence-based exclusion and
  fallback over declared record lists, with whole-input admission and Rust/Go
  helpers for explicitly prepared host conversion results.
- Periodic bindings declare host ownership, typed context/read inputs, fixed-rate
  timing, serial work and acknowledged stop. Controlled Rust/Go observations verify
  actual scoped occurrences; native generation retains the explicit host obligation.
- Clock-reading newtypes retain encoding and origin requirements. Native and
  conformance Rust/Go normalize observed readings only with matching source/epoch
  authority. New cause, selection-plan and reading-contract deltas use `ess-diff/3`.

### Fixed

- Compact predicates refuse trailing Boolean syntax after a quoted literal and point
  to structured `any`, `all` or `not`. Rust, Go and browser admission agree.
- Structured text comparisons preserve literal values across canonical round trips.
  Comparisons requiring the corrected text reader select suite/8 or coverage suite/9;
  earlier suite envelopes refuse those forms before execution.
- Go list selection validates canonical primitive types and rejects incorrectly typed
  list members, including values after an otherwise valid first match.
- CLI regression coverage verifies complete compiled view declarations reach both
  stdout and disk. Report adoption guidance distinguishes report/2 failure and skip counts.

- Closed-enum outcome partitions can validate and synthesize witnesses without a
  fictional default. Missing and overlapping values are reported from the declared
  finite domain; unsupported or unknown domains retain conservative requirements.
- Binding documentation describes enum membership only when the compiler reached the
  representation within its existing traversal bound. String-backed literals explicitly
  state that type invariants and external resources are not checked.

## [0.22.2] — 2026-09-10

### Documentation

- Refresh the dated published-release observation to 0.22.1 while preserving the scope of
  earlier conformance evidence and the generated current-source support matrix.

### Fixed

- Shared Gates 0.1.1 requires exact automation authors on every post-baseline commit before
  scanning or receipt reuse. Local hooks also require exact bot author and committer.
- Classify the two native xattr helpers explicitly in consumer discovery, without granting
  model support or changing the frozen initial accounting baseline.

- Generated output accepts SELinux and SMACK access labels imposed by the platform. Foreign
  attributes, file capabilities, ACLs and overlay control attributes still refuse publication;
  metadata outside the ownership ledger is never silently discarded.

## [0.22.1] — 2026-09-10

### Fixed

- **The release gate is green at the tag again.** 0.22.0 was tagged from a commit whose own
  `task check` failed — eleven `ess-xtask` tests — so its `Release` run published no archives, and
  0.21.0 had failed the same way. Two causes:
  - The three reviewed `wire:RawSpecFile#/definitions` rows in
    `crates/edge/ess-xtask/src/consumer_coverage/reviewed-schema-metadata.json` carried the
    definitions-container digest from before `delivery: at_most_once`. The container changed with
    that word and the rows were not re-reviewed. Re-reviewed here: the reason and the decision page
    still hold, and only the shape digest moves.
  - `website/docs/status/where-this-stands.md` states the workspace version inside the rendered
    support block, so a version bump that does not re-run `cargo xtask support` leaves
    `support-check` red at exactly the commit a tag points at. Re-rendered for this version; a
    release commit carries the re-render beside the bump.
  - `fuzz/Cargo.lock` still pinned the workspace crates at 0.21.0: the 0.22.0 bump did not touch
    it, so `fuzz-check`'s `--locked` builds refuse at the tag. Updated beside the root lock.

## [0.22.0] — 2026-09-10

### Added

- Bindings accept `delivery: at_most_once` for one attempt without redelivery. Loss remains
  possible, and the guarantee does not impose an idempotency obligation on the handler.
- OpenAPI requires `Idempotency-Key` only for commands invoked by an `at_least_once` binding.
  AsyncAPI, documentation, graph and browser projections describe both delivery guarantees.
- Conformance records `BindingGap::DeliverySingleAttempt` instead of synthesizing a redelivery
  for an `at_most_once` binding. Existing `at_least_once` scenarios remain unchanged.
- `BindingChange::DeliveryChanged` reports changes between delivery guarantees. The published
  schema admits the new value; the format remains `ess/1`, with existing IR and digests unchanged.

### Changed

- Common source security and privacy checks use pinned public Gates tooling and
  signed local evidence. Bot delivery no longer requires an Atlas checkout.
- The repository test runner declares the same compiler and wrapper profile as
  consumer qualification, so the compiled-provider regression runs with admissible evidence.
- Consumer checks refuse drift in the ESS evolution preservation mapping before running
  expensive extraction and behavioral cases. Existing semantic eligibility remains unchanged.
- CI disables the consumer-check lane by explicit operator request. Local `task check`
  and `task consumer-check` retain the complete consumer coverage exercise.

## [0.21.0] — 2026-09-10

### Added

- Typed CLI presentation bindings through `ess-cli/1`, `ess specify cli` and
  `ess generate cli`. Local actions, service calls and schema-selected dynamic
  calls produce deterministic Rust/Clap packages, help and Bash completion.
  Generated adapters validate typed inputs, results and errors, keep process
  context separate from payloads, and support protected credential entry.
  Application behavior is supplied through explicit handlers; the default handler
  reports unavailable.
- Finite deployment recovery for the `SingleHostGeneratedHelm1` profile:
  explicit authority admission, a durable invocation journal, authenticated
  observations and bounded Helm execution. Each operation attempts at most one
  mutation; uncertainty remains explicit instead of implying rollback or retry.
- Generated-output ownership records, complete owner inventories and recovery of
  interrupted publication. Native path admission protects authored and foreign
  output, preserves supported filename spelling and checks filesystem conflicts
  before publication.

- Native `ess verify bindings` connects exact implementation selections to scoped Kubernetes
  workload templates, with deterministic JSON/Markdown and satisfied, violated or unknown exits.
  Mutable tags and source-to-image provenance remain unknown; live collection never falls back
  to a cached observation. Explicit `ess-realization/2` admits implementation-only selections
  without inventing executable entrypoints; v1 admission and canonical bytes remain unchanged.

- Native namespace topology collection with `--namespace`: exact namespace and referenced-node
  reads, payload omission before writing, and typed coverage in observation/IR version 2.
  Graph and drift retain the scope; intent checks withhold conclusions and projection refuses
  omitted content. Failed cluster reads no longer retry in the current namespace, and unsupported
  selector terms are refused instead of becoming match-all selectors.

- Opt-in `ess-conformance/5` records selected generated and authored coverage,
  omitted scenarios, source identities and every refusal occurrence. Checked
  `ess-conformance-input/1` carriers retain original suite and parent bytes;
  Rust, generated Go, the CLI and the generic browser admit complete lineage
  before execution. Report 2 distinguishes complete passing conformance from
  empty, unknown or incomplete coverage. Browser replay and impact analysis
  retain the same selection boundary. Legacy suite/report meanings and defaults
  remain unchanged.
- Executable offline registry examples for generated source-syntax and contract
  schemas, using adopter-owned resource IDs and separate strict selector envelopes.
  Generated schema bytes remain unchanged; syntax admission, system semantics and
  restricted TypeScript projection have distinct documented boundaries.

### Fixed

- Exact numeric predicates preserve integer distinctions that binary64 cannot
  represent across Rust, generated Go and browser execution. Shared primitive
  admission aligns integer bounds, decimal and base64 grammar; strings are never
  silently treated as numeric facts.
- Migrated command diagnostics carry typed rule identity and source sites through
  validation and compilation, so changing message wording does not change their
  codes or locations. Existing rendered location fields remain available.
- Concurrent cache-writer tests provision independent authority registries while
  retaining the shared-cache race. Firefox tests use browser-assigned ports to
  avoid port reservation races, and generated CLI packages are checked as
  independent adopter workspaces.
- Offline specification fuzzing exercises real source readers, generated ownership
  checks and bounded retained conformance inputs, with deterministic regression
  replay and explicit unsupported coverage.

- Specification and scenario commands accept an optional `ess-inputs.yaml` manifest
  with exact file lists, allowing nested authored inputs alongside generated files.
  Invalid selections refuse before outputs or execution; selected source identities
  and original bytes remain intact. Existing layouts work without a manifest, and
  recursive legacy model discovery visits directory aliases deterministically.
- Release commands distinguish consistency checks, OCI content verification and
  conformance qualification. New check-conformance and publish-conformance routes
  require a complete nonempty passing report for the exact expected selection and
  compiled context. The release action snapshots those inputs before checks, rejects
  inconsistent context before effects, and uploads the checked report bytes. Action
  adopters must update its required inputs and ESS revision together; producer origin,
  signatures and artifact execution remain unverified.
- The browser test harness waits for Firefox's WebSocket route, retrying its startup 404 within
  the existing deadline while preserving strict upgrade validation and response evidence.

- Both generic replay players preserve typed inputs and ordered declarations, mark
  unavailable assignment, subject and view results as unknown, and cancel stale
  playback callbacks after reset, selection or pause. Expectations remain
  unexecuted; existing suite and replay formats retain their bytes.
- Public capability documentation now distinguishes current source from the separately
  observed release, describes the actual site output and four synthesis targets, and
  checks the maintained support table against real CLI and projection outputs offline.
- The model reference and specification/realization guides distinguish logical
  components, interface contracts and delivery metadata, including the current
  single-reach limit and the separate model and realization digest boundaries.
- Release-bundle and Helm cache hits now verify the requested original OCI manifest
  and every referenced blob's size and digest. Legacy cache entries trigger cold
  acquisition, corrupt proof entries refuse, and Helm consumes a private verified
  chart snapshot. Cold fetches have bounded reads and one shared deadline.

## [0.20.0] — 2026-09-06

### Added

- Standalone TypeScript normalization from `Plan::typescript(package)` and
  `normalize-generate --target typescript --package NAME`. Generated ES2022 ESM
  packages execute formats 1–6 from exact JSON text, use bigint for exact integer
  representation, retain source pins and expose strict retained-base64 helpers.
  The fixed schema profile refuses unsupported constraints before generation;
  `uniqueItems: true` is explicitly outside that profile. Complete Rust/Go maps
  retain their bytes at the same generator version.
- Authored `ess/2` adds finite `Binary64` fields, distinct from integer and decimal
  values. Model projection retains compiler-owned numeric locations; old authored
  formats and Binary64 map keys refuse at every declared type position.
  `ess-normalization/5` requires explicit input paths and adds token-preserving
  `binary64_literal` constants and finite `binary64` conversion/steps. Reference
  and generated Rust/Go preserve signed zero, subnormals and nearest-even rounding.
  Two typed Binary64 operands use IEEE equality; authored model predicates retain
  their existing Number comparisons. Complete format 1–4 generated maps remain
  frozen. Whole-system synthesis and conformance refuse unsupported Binary64
  before publication; TypeScript structural output reports the finite codec obligation.
- Standalone model Rust/Go libraries now emit checked finite Binary64 wrappers.
  Original-token codecs preserve signed zero, subnormals and nearest-even rounding
  through supported aliases, recursive containers and unions. Rust requires
  source-backed Serde decoding; mixed declared-field/Binary64-extra records refuse
  before output. Existing non-Binary64 generated maps remain unchanged.
- `ess-normalization/6` adds explicit fixed string array preparation and checked
  `position` reads in the reference, Rust and Go targets. Declared boundaries
  preserve absence, turn null values/elements into empty strings, pad short arrays
  and discard excess tokens after strict lexical checks. Active policies require
  original JSON text. Format 6 retains target report 3; complete format 1–5 maps
  remain byte-identical at the same generator version.
- Opt-in `ess-conformance-report/2` separates passed, failed, error, unsupported
  and skipped counts, binding outcomes to the exact executed suite bytes.
  Rust/CLI also expose checked `ess-conformance-run/2` detailed output; generated
  Go supports standalone report 2 and explicit strict execution. Suite versions
  1–4 retain unknown coverage, so these counts cannot establish complete
  conformance. Report 1 and diagnostic defaults retain their existing behavior.
- Checked `ess-openapi-import/1` envelopes retain original source identity and
  semantic accounting. Reloading verifies the source digest, normalization and
  derived interface before projection; constraints that cannot be preserved
  produce located gaps or refusals. Legacy `ess-service-interface/1` readers
  retain their existing representation.
- `ess-normalization/4` explicitly captures selected JSON field, array-item or root
  tokens as canonical standard base64 before first-stage schema validation. Exact
  token spelling, duplicate members and huge numeric lexemes are retained inside
  captures; JSON grammar, Unicode and the 64-level depth bound remain enforced.
  Reference, generated Rust and Go expose strict base64-to-JSON entrypoints for
  separately checked retained-document composition. Decoded-value APIs refuse
  capture branches without original token bytes. Targets use report version 3;
  frozen legacy templates preserve formats 1–3 emitted bytes and file maps.
- `ess-normalization/3` model-owned stage roots, pinned to complete compiler
  provenance and explicit type selections. `Plan::check_with_models` and CLI
  `--model` inputs reuse checked model wire projections without duplicate schemas
  or trusted imported annotations. Rust and Go retain model sources and version 2
  target reports. Unevaluated model invariants refuse planning; existing Go pattern
  limits still apply. Versions 1 and 2 retain their bundle recipe representation.
- Explicit `ess-normalization/2` ordered string concatenation/joining, exact integer
  rendering, list concatenation, original collection indices, filtered mapping and
  first-match selection. The reference engine and generated Rust libraries preserve
  order, duplicate values and lazy selected-value evaluation. Version 1 refuses the
  new operations and retains its existing semantics and canonical representation.
- Version 2 branch-specific `binary64_inputs` declarations and ordered
  `binary64_to_integer` conversion with finite multiply/minimum/maximum steps,
  nearest-even decoding and explicit out-of-range refusal. Undeclared numbers
  keep the exact JSON policy; signed integer scaling remains separately governed
  by its reject/wrap policy. Reference, CLI and generated Rust share the semantics.
- Standalone Go normalization libraries from `Plan::go(package, module)`, with
  typed operation bindings, offline pinned schema validation, exact integer and
  declared binary64 input policies, and complete source/file provenance. Native
  Go fixtures exercise old, ordered and numeric recipes against reference results
  and located refusals. The exact frozen base64 pattern used by model `Bytes` is
  qualified against the pinned reference through a shared ASCII, Unicode, padding
  and long-input corpus in generated Go and Rust. Every other selected pattern
  retains its source-located `go_schema_pattern` generation refusal.
- `ess generate schema normalize-generate` exposes Rust, Go and TypeScript normalization
  libraries with explicit package/module identity and complete source provenance.
  It checks every branch and target before destination preflight, protects source
  inputs, and offers read-only planned-file drift checking through `--check`.

### Changed

- Composition documentation states the generated client's selected-operation and
  model-identity guarantees alongside its byte-buffer transport boundary. An
  executable downstream example shows compatible and incompatible payloads
  forwarded unchanged, with separate authority and endpoint/error controls.
- Document the frozen normalization equality limitation: formats 5/6 compare two
  floating representations numerically even in an admitted Integer expression.
  TypeScript preserves reference behavior; mixed integer/floating operands retain
  integer eligibility refusal. Static Binary64 admission and output provenance
  remain distinct. This release does not tighten the core equality contract.
- In this pre-1.0 minor release, `ess_synth::{go,clap}::workspace` return
  `Result<Emission, TargetFailure>`. Their new finite-codec failures use
  `ess-target-failure/2`; Rust/Web failure envelopes keep version 1 and old bytes.
  `ess_conformance::{go,web}::emit`, `ConformanceSuite::to_canonical_json`, and
  `Runner::run` now return `Result` with a located `AdmissionError`. Readers,
  model producers, direct typed suites and CLI routes reject Binary64 before
  artifact creation or target interaction, including sparse models with no
  generated scenarios. Existing admitted suite bytes remain unchanged.

### Fixed

- Specification admission checks complete expression paths, both operands,
  membership values and lexical collection bindings across invariant, command
  and view owners. Conformance reuses the same type rules while retaining its
  separate projection and witness limits; authored operand errors are distinct
  from unreadable paths.
- Authored conformance commands refuse an explicitly selected directory with no
  immediate lowercase YAML inputs before writing artifacts or selecting a runner.
  Diagnostics explain shallow discovery. Omitted selections, direct files and
  committed suites retain their existing behavior.

### Changed

- Define execution recovery boundaries for interrupted apply and removal, manual
  drift and fresh observation. Current absence does not establish who removed a
  release. Applied-state modeling and executable recovery remain follow-on work.

## [0.19.0] — 2026-09-05

### Changed

- Rust/Web workspace emitters and synthesis facades now return checked `Result`
  values. Complete `ess-target-failure/1` refusals carry the neutral plan and
  source-located causes before any artifacts are written. Callers must handle the
  fallible API; successful plans and generated bytes retain their contract.
- Sliced provenance uses the explicit `slice-sha256/2:` digest profile. Regenerate
  older sliced artifacts when adopting this release. Semantic diff/impact now
  accounts for previously omitted constructs, served views and reusable row shapes.

### Added

- Source-pinned normalization library with strict `ess-normalization/1` recipes,
  explicit external dispatch, ordered input/output schema boundaries, separate
  missing/null behavior, lazy choices, case-sensitive string-prefix selection,
  signed-integer overflow policies, collection
  mapping and distinct-category counts. Every branch checks before reference execution.
  `schema normalize-check` checks and canonicalizes recipes; `schema normalize-run`
  executes an explicit branch without overwriting any input. The JSON text boundary
  refuses duplicate keys and numbers that cannot round-trip without precision loss.
  The Rust library API also emits standalone normalization crates with an
  `ess-normalization-target/1` provenance report. Go/TypeScript normalization targets
  and a target-generation CLI remain pending; structural libraries are not application decoders.

- Complete JSON Schema document-root import (`schema import-document`), preserving
  the root record, local definition closure and original source locations through
  validation and all three data targets. Explicit `ess-schema-bundle/2` root identity
  is replay-checked; component-bundle `/1` bytes remain unchanged. Conflicting root
  names, incompatible dialects and unsupported resource references refuse.

- Direct ESS-model data realization (`generate types`) with explicit qualified roots
  or all-type selection. Reuses the existing schema wire mapping and shared native/TS
  targets, refuses wire-key collisions and records model versus bundle input provenance
  in `ess-types-report/3`. Model invariants, map-key validation and TypeScript nominal
  identity limitations remain explicit obligations, not silently claimed behavior.

- Root-selected structural type planning over checked schema bundles and accounted
  Go, Rust and TypeScript data-only targets (`schema types-bundle`). Requiredness, nullable values,
  reference siblings, open objects and prefix tuples retain explicit shape, source
  provenance and runtime obligations. Native packages include presence-aware JSON
  codecs, exact number retention and explicit package/module identity in the versioned
  target report. Application decoder semantics remain separate from these structural targets.

- Qualified schema-only component import with explicit JSON Schema 2020-12 interpretation,
  source-byte retention, complete local reference closure and persisted replay checks.
  `schema import-bundle`, `project-bundle` and `validate-bundle` do not fabricate a service,
  apply decoder defaults or silently accept unsupported schema semantics.

- Authored site pages resolve links against explicitly included source documents and
  `--asset` UTF-8 downloads. `--front-page` preserves an override's source location;
  `--strict-links` refuses unpublished local targets with source-line diagnostics
  before output is written. Downloads share the existing output containment checks.

- A source-backed format/digest catalogue and historical maturity outlook, together
  with preserved configuration and invariant planning from older worktrees.

### Fixed

- CI explicitly provisions the WASM compiler target required by generated-workspace
  feasibility checks, including the shared release gate.
- Kubernetes imports reject malformed Secret shapes and redact failed subprocess
  diagnostics before credential-bearing values reach output.
- CLI generation preflights complete destination sets, including composed outputs,
  to reject containment and alias collisions before writes.
- Persisted delivery documents and standalone conformance reports validate claims
  through generic deserialization as well as explicit readers. Existing conformance
  formats remain current; the successor coverage formats are designs, not shipped APIs.
- Checked infrastructure model transformations preserve owning handles and resolved
  reference membership. TypeScript projection checks one final binding namespace.
- Rust/Web feasibility checks reject generated name, path, recursive layout and
  incompatible binding representations. Web dependency-module and outcome-arm
  buffer/encoder collisions are checked in their actual scopes; legal names elsewhere
  remain valid. Delivery-arm checks also account for the actual ordering of local
  bindings without rejecting legal first-input transformations. Web workspaces with
  no published events emit a valid empty event log. Supported Integer, Boolean and
  Bytes map-key decoders borrow nested diagnostic paths correctly in HTTP/Web output.

- Specification validation refuses colliding effective wire field names across structs,
  entity identity/state/fields, command inputs, event/error payloads, view rows and
  separate view parameters before any projection can silently overwrite a property.

- Long unbroken identifiers in authored prose wrap within narrow site viewports,
  including links and emphasized text; code listings retain horizontal scrolling.

- Authored Markdown `mermaid` fences in generated HTML sites now use the bundled
  diagram renderer, just like generated diagrams. Other fenced code remains a
  listing, and diagram source remains escaped and readable without JavaScript.

## [0.18.0] — 2026-09-04

### Added

- **A specification's scenarios can be rendered as a page somebody presses play on.**
  `ess verify conform web` emits a player: the scenarios on the left, a swimlane in the middle with
  one lane per actor and one row per act, and the state, the views and an optional device surface on
  the right. It is emitted for any specification and knows nothing about any of them — the page and
  the engine are static assets, and the only generated file is `model.json`, the projection the page
  reads.

  The reason to have it is that a specification nobody has run is a specification nobody has checked,
  and until now the only way to run one was to hand-write an implementation of it. Two exist —
  `reference::Billing` and `reference::Oracle` — and they exist so a generated suite has a
  known-good target, not so that every adopter writes one before seeing anything move.

  It **replays rather than executes**, and says so on the page. A scenario declares which outcome
  each command took; the player applies the effect the model attaches to that outcome. Every
  transition it shows is the model's — an outcome names its transition and the states it runs from —
  so a walk that stays legal says the specification is coherent, never that an implementation works.

  Three things the page keeps apart, because the model does: **state** is the truth now, a **view**
  is a projection with a filter, parameters and a consistency, and the **UI** is whatever a hand-
  written `skin.js` beside the emitted files renders. A view that selects nothing shows no rows; one
  whose parameter nothing has bound says which parameter it wants; an `eventual` one is allowed to be
  behind the state panel next to it.

  A binding's consequence is drawn in a lane of its own, dashed, because the model declares it and no
  scenario asserts it. That lane is where a command runs on nobody's grant, which is visible rather
  than argued about.

  `assets/vue.esm-browser.prod.js` is vendored unmodified with its licence beside it, the way
  `assets/mermaid.min.js` already is. No `package.json` enters the repository.

## [0.17.0] — 2026-09-04

> **No release was published for this version, and the tag does not carry what is written below.**
> `0.17.0` was cut from a branch off 0.16.0 holding the scenario player, while the halt assertion
> described here was on `main`; neither commit is an ancestor of the other, and `halts_after`
> appears zero times at the tag. The release workflow for it produced no assets. **Everything in
> this section first ships in 0.18.0**, which is the first release to hold both. A binary that
> calls itself 0.17.0 has one of the two features and which one depends on where it was built —
> check it for `halts_after` rather than trusting the number.

### Added

- **An authored scenario can claim that a consumer halted an ordered scan.** The six assertion forms
  are all predicates over the rows a read returned — `contains`, `excludes`, `counts`, `ranked`,
  `at`, `satisfies` — and two implementations that return the same rows are indistinguishable under
  every one of them. "The producer stopped" is exactly the fact that separates them, and until now
  the format could not say it: a migration of an existing matcher suite hit the wall twice,
  refused to write a prefix assertion in its place, and quoted this crate's own documentation back —
  *a prefix read in silence is still a prefix*. The claim it could not make is `ScanOrdered`
  returning "stop" after two of three elements, and the implementation it would have hidden is real:
  one of the two engines has no early-stop iterator at all.

- **`halts_after: <n>`**, the seventh claim key, exclusive with the other six. A reader of the view
  takes `n` rows, says stop, and the producer stops too. It compiles to a step of its own rather
  than to a seventh `ViewExpectation`, and that is the whole design: an expectation is decided
  against the rows a read returned, so a claim filed there would be decided by evidence that cannot
  see it. It changes the **read** instead.

- **Two steps and one target method.** `expect_halt` and `eventually_halt` join the closed
  vocabulary, which now has nineteen words; which of the two a scenario gets is read off the view's
  declared consistency, exactly as it is for every other claim about a view. `ConformanceTarget`
  gains `scan_view`, with a default body answering `Unsupported`, so a target written against the
  earlier interface compiles unchanged; the emitted Go runner asks for an optional `OrderedReader`
  interface for the same reason. A target that cannot read a view a row at a time reports the
  scenario **unsupported**, which §28 makes a failing run. There is no path on which a scan nobody
  stopped passes.

- **Two observations, and the claim needs both.** `scan_view` reports how many rows the ordered
  *source* produced and whether the read ended because the reader said stop — facts about the
  target's own control flow, never a verdict. The count alone is satisfied by a listing that
  happened to hold exactly `n` rows and ran out; the flag alone is satisfied by a target that
  materialised everything and then broke out of a loop over the copy. An adopter can report both
  without instrumentation, because the callback shape is the ordinary one every ordered collection
  already has.

- **One refusal**, `ESS-AUTHOR-034`: a halt claimed after no rows at all. A reader that takes none
  never sees a row and so never says stop, and what an honest source produced before being refused
  its first row differs between two implementations that are both right. A halt claimed of a view
  that declares no order is refused by `ESS-AUTHOR-024`, which already says so — one mistake, one
  repair, one code. The format now numbers thirty-four, and `tests/authored.rs` still holds a case
  per code and a case asserting the numbering and the documents agree.

### Changed

- **`ess-conformance/4`.** The step vocabulary grew, which is a change to the shape of the persisted
  document, and that shape is exactly what a suite format versions — the same argument `3` made, on
  the same reader. An old Rust reader parses a closed tagged enum, so a `4`-shaped suite labelled
  `3` fails with `unknown variant`, blaming the document for the age of the tool; an old Go runner
  reports a step it does not know as skipped, which is the right answer reached by accident.
  `SUPPORTED_SUITE_FORMATS` keeps `1`, `2` and `3`, because a `3` suite means in `4` exactly what it
  meant in `3`. The committed suites under `suites/generated/` are regenerated at the new number and
  are otherwise byte-identical.

Written as 0.17.0; released in 0.18.0. See the note at the top of this section.

## [0.16.0] — 2026-09-04

### Added

- **An authored scenario can claim a length of time.** `ess-scenario/1` could say what happened and
  in what order, and nothing about how long anything took: `at:` ordered the file and reached no
  runner. A migration of an existing scenario suite into the format reported that as its one class
  of loss — a twenty-second hold that *is* an experiment's independent variable, and a handful of
  timer windows and margins, all of them gaps between two instants and enforced by nothing. A
  system that fires every timer the moment it is armed passed every check ESS could write.

- **Three bounds, each on an anchor somebody wrote.** An act names its instant with `mark:`, and a
  later act states what must be true of the gap: `not_before:` is the hold, `within:` is the
  deadline, and `quiet: {for: …, events: […]}` is the bounded negative. Every window names the
  instant it opens at, and there is no implicit anchor anywhere — the suite this was built for had
  negatives whose window opened wherever the preceding block happened to end, so inserting one
  arrangement step moved five assertions and no diff showed it.

- **`at:` is load-bearing at last.** It still reaches no runner, and it is now what a duration claim
  is held against: `not_before: PT20S` in a file whose two instants are five seconds apart is a
  document saying two things, and it is refused rather than compiled into whichever one the compiler
  read first.

- **Six refusals**, `ESS-AUTHOR-028` to `ESS-AUTHOR-033`: a window measured from an instant nothing
  marked, one name for two instants, a window of no seconds, a bounded negative that forbids no
  event, a claim the timeline contradicts, and a window stating other than exactly one bound. The
  format now numbers thirty-three, and `tests/authored.rs` still holds a case per code and a case
  asserting the numbering and the documents agree.

- **Four steps and two target methods.** `mark_instant`, `expect_not_before`, `expect_within` and
  `expect_quiet` join the closed vocabulary, which now has seventeen words. `ConformanceTarget`
  gains `mark_instant` and `observe_elapsed`, both with default bodies answering `Unsupported`, so a
  target written against the earlier interface compiles unchanged; the emitted Go runner asks for an
  optional `Clock` interface for the same reason. A target that implements neither reports the
  scenario **unsupported**, which §28 makes a failing run. There is no path on which an unheld
  window passes.

- **The clock stays the target's.** A duration claim could have been built on wall-clock waiting,
  which makes every suite slow and flaky; on a logical clock, which most systems have none of; or on
  an observation reported after the fact, which on its own cannot make twenty seconds happen. This
  asks for the third and permits the first two to produce it: the suite states a *length* and the
  *instant* it is measured from, `observe_elapsed` says how much of the window to let close before
  answering, and the target reports a reading in milliseconds it stands behind. An end-to-end target
  waits; an in-memory target advances a clock it owns and answers instantly; the runner compares the
  reading with the claim and will not round towards it.

### Changed

- **`ess-conformance/3`.** The step vocabulary grew, which is a change to the shape of the persisted
  document, and that shape is exactly what a suite format versions. The reader this number is for is
  the one that would otherwise be worst off: an old Rust reader parses a closed tagged enum, so a
  `3`-shaped suite labelled `2` fails with `unknown variant` — a message blaming the document for
  the age of the tool. An old *Go* runner does not return a wrong verdict here; its step switch
  abandons a scenario whose first word it does not know and reports it skipped, which is the right
  answer reached by accident. `SUPPORTED_SUITE_FORMATS` keeps `1` and `2`, because a `2` suite means
  in `3` exactly what it meant in `2`. The committed suites under `suites/generated/` are
  regenerated at the new number and are otherwise byte-identical.

Releases 0.16.0.

## [0.15.0] — 2026-09-04

### Added

- **A specification can carry the scenarios an author wrote.** `ess verify conform` had two verbs
  and neither read a scenario anybody wrote: `synthesize` generates what the specification obliges,
  and `run` executes a generated or committed suite. What was missing was an authoring surface, and
  the reason it is needed is a refusal synthesis already prints — *the contract is declared; the
  algorithm is not*. A router's matching order, a scorer's tie-break and the rule that decides which
  of two waiting calls is dispatched first are not derivable from any model, and until now the only
  places to write them down were a bespoke runner in each consuming repository or nowhere.

- **`ess-scenario/1`**, the document. An arrangement of modelled entity instances, an ordered
  timeline of modelled commands with explicit instants, and expectations in the vocabulary a suite
  already has — `contains`, `excludes`, `counts`, `ranked`, `at`, `satisfies`, over literals,
  captured instances and observed event fields. Three decisions in it are worth stating. The
  timeline's instants must strictly ascend, because a list is ordered by where its entries sit on
  the page and moving two blocks would otherwise change what the scenario means, silently. Whether a
  view assertion retries is read off the view's declared consistency and never written by the
  author, and the ranking a positional claim is relative to is the view's own `order_by:` — a second
  copy is the copy that goes stale. And a reference is spelled `{$instance: …}`, because a declared
  struct may perfectly well have a field called `instance` and `$` cannot begin an ESS field name.

- **Twenty-seven refusals**, one per way a scenario can fail to typecheck against the model, each
  with a stable `ESS-AUTHOR-nnn` code, the file it was read from and what would have to change. A
  scenario naming a command, actor, outcome, event, error, view, entity, field, enum variant or
  lifecycle state the specification does not declare is refused when it is compiled rather than at
  the first run that reaches it — which is the whole value over a bespoke runner, where a scenario
  naming a field that was renamed last week keeps passing in each consumer independently until
  something executes it.

- **`ess verify conform author`**, and `--scenarios` on `synthesize` and `run`. An authored scenario
  compiles into the same `ess-conformance/2` document synthesis emits, over the same closed step
  vocabulary, and runs on the runners that already exist — the Rust one and the emitted Go one —
  with no change to `ConformanceTarget`. The committed billing suite now holds thirty scenarios,
  twenty-nine obligations and one assertion, and the Go conformance test runs all thirty against a
  hand-written implementation with the fixture untouched.

- **The two populations are told apart by their ids.** `ScenarioId::Authored` renders
  `<domain>/authored/<name>`, so a suite, a report, a fault matrix and a `go test -run` filter can
  each tell an obligation the specification derived from an assertion a person made, without being
  told. A coverage number that counted the second as the first would describe a model that does not
  exist. The format stays `ess-conformance/2`: the id is a new word in a vocabulary that already
  grew once, an old Go runner executes an authored scenario correctly because every step in it is
  one it already knows, and the number moves for what an old reader does *wrong*, not for what it
  has not seen.

### Changed

- A value naming something a declared enum does not have as a variant is now its own refusal rather
  than a wrong shape. The repair can be stated exactly — the model declares a closed set — where
  `expected one of Email, Post, found a string` reads as a type error about a value whose type is
  right. It is what lets an authored scenario distinguish a misspelt lifecycle state from a misspelt
  enum variant, and name the entity in the first case.

Releases 0.15.0.

## [0.14.0] — 2026-09-04

### Added

- A component can declare that its callers are people at a terminal. `reached_by: command_line`
  is a third answer to the question the other two already answer — *where are the callers* — and
  like them it names no wire, no port, no path and no verb. What it states is that the surface
  leaves the process as a **grammar** rather than as a call, which is the one fact neither
  `in_process` nor `network` can state: a command-line caller is deployed with the binary and is
  not a program.

- A `cli:` block says where each accepted command sits in that grammar. Paths within a group are
  derived from `naming.wire`, as `OpenAPI` paths already are; grouping is declared, because which
  *activity* a command belongs to cannot be derived from anything the model holds. Eight refusals
  come with it, and they are the reason the tree is declared here rather than written beside a
  parser: a block on a component reached another way, a command-line surface with no block, a
  placed command the component does not accept, a placed view no domain it owns projects, an
  accepted command or a projected view the tree places nowhere, and either placed twice.

  The view half exists because of a defect found in a consuming repository rather than imagined
  here. `connectors` serves `kubernetes.workloads` from its personal-local daemon and has no
  command-line verb that reads a datasource at all, so an operator on that machine cannot reach a
  projection the process beside them is already publishing. Nobody wrote that down until somebody
  noticed. It is now a refusal at `ess validate`, before a tree is generated from a declaration
  that forgot it.

- `ess generate synthesize --target clap` emits the grammar and the completion of it: a `clap`
  command tree, one flag per declared input field, a `Handler` trait carrying one obligation per
  word the tree places, and a `completions` verb that writes a script for every shell `clap`
  supports. An enum-typed field completes its whole closed set, so a shell completes the *values*
  a flag accepts and not merely the word in front of them; a field the model cannot enumerate
  completes as free text, because offering a guess would complete values the system refuses.

  It emits no type layer. The Rust target already emits every input, outcome, event and error as
  a type, and a fourth rendering of that layer would be a fourth thing to keep in step — so a
  handler receives `clap::ArgMatches`, and `TARGET.md` states that as a weakening rather than
  leaving it to be discovered.

  The format is still `ess/1`. Both additions serialize out when unset, so every existing
  document digests exactly as it did; the published schema grows by 93 lines and loses nothing.

## [0.13.5] — 2026-09-04

### Added

- The reusable component-release action accepts an exact Rust toolchain and optional exact Node
  and pnpm toolchains for repository-owned checks. Components with generated browser surfaces can
  now use the same ESS release path without preinstalled runner tools or a bespoke release job.

## [0.13.4] — 2026-09-04

### Fixed

- The component-release composite action invokes its packaged script through Bash, so clean GitHub
  Actions checkouts do not depend on a repository executable bit.

## [0.13.3] — 2026-09-04

### Fixed

- Helm projections now materialize every typed runtime secret slot as a credential-free
  `{name, key}` default and describe that closed shape in the values schema. A newly projected
  chart therefore renders and lints before an environment supplies its Secret object name.

### Added

- The ESS-owned `release-component` action lets any component repository run its own gate, build or
  adopt an exact runtime image, package and sign its chart, publish SBOM/provenance/signature/
  conformance evidence, verify release manifests, and publish the canonical OCI component bundle.
  It has no Service SDK manifest or registry-coordinate assumptions.

## [0.13.2] — 2026-09-04

### Fixed

- Canonical build IR restores an omitted empty secret set while reading, so compiler output
  round-trips through release verification and OCI bundle construction.

## [0.13.1] — 2026-09-04

### Fixed

- Configuration-neutral Helm projections now provide a schema-valid default service account,
  allowing a freshly generated chart to pass `helm lint` before private environment bindings
  replace it.

## [0.13.0] — 2026-09-04

### Added

- `ess-component/1` and canonical `ess-component-ir/1` make the implementation repository the
  owner of its semantic, realization, build, runtime, and independent runtime/chart release units.
- `ess-release-bundle/1` carries the complete verified release chain as one OCI payload. `ess
  generate release publish` uses ORAS at the credential edge; `ess generate release fetch` requires
  a digest-pinned source, revalidates canonical bytes, and caches them by OCI manifest digest.
- `ess generate build execute` retains the deterministic BuildKit projection and invokes Docker
  Buildx Bake. `ess generate deployment reconcile` computes the affected release set, follows the
  rollout DAG, fetches charts by digest, and invokes Helm only for changed releases. It refuses
  implicit removal.
- Runtime models can declare component-owned HTTP endpoints, named persistent volumes, and explicit
  container mounts. Helm projection now emits Services, workload-specific selectors, stateful
  governing Services, claims, and mounts. Named required endpoints can be derived from locked
  component or external-system providers without duplicating URLs in environment bindings.

### Changed

- Side effects are an explicit CLI executor boundary. The deployment compiler and every projection
  remain deterministic and offline while BuildKit, OCI, and Helm execution reuse their exact IR.

## [0.12.0] — 2026-09-04

### Changed

- **`ess --help` lists four commands, one per area, and every verb keeps the spelling it had.**
  The crates moved under `crates/{specify,generate,verify,infra}/` in 0.11.1; the command surface
  now says the same thing, so where a thing is implemented and how it is spelled are one fact
  instead of two. The first level is `specify`, `generate`, `verify`, `infra` and nothing else.
- **Every flat spelling is a hidden alias of its area path.** `ess validate --path .` is
  `ess specify validate --path .`: the same arguments, and when the command runs, the same stdout,
  the same stderr and the same exit status, with no deprecation line anywhere. For a refusal clap
  writes — a missing required argument — and for `--help`, only the `Usage:` line differs, because
  it names the path that was typed, which is what the flat spelling has always printed. The alias
  is left out of `--help` only so the listing stays the four areas. Both spellings are mounted from
  one definition in the derive, so they cannot drift apart, and a test enumerates every leaf of the
  clap tree and asserts the pairing rather than a list somebody keeps up to date. Nothing is
  deprecated and no pinned caller — agentide's gate invokes `ess compile` and `ess generate` by
  name — needs changing.

  | Flat spelling | Area path |
  |---|---|
  | `ess validate` | `ess specify validate` |
  | `ess compile` | `ess specify compile` |
  | `ess compose` | `ess specify compose` |
  | `ess inspect` | `ess specify inspect` |
  | `ess graph` | `ess specify graph` |
  | `ess realization` | `ess specify realization` |
  | `ess runtime` | `ess specify runtime` |
  | `ess generate` | `ess generate generate` |
  | `ess synthesize` | `ess generate synthesize` |
  | `ess project` | `ess generate project` |
  | `ess schema` | `ess generate schema` |
  | `ess build` | `ess generate build` |
  | `ess release` | `ess generate release` |
  | `ess stack` | `ess generate stack` |
  | `ess deployment` | `ess generate deployment` |
  | `ess conform` | `ess verify conform` |
  | `ess diff` | `ess verify diff` |
  | `ess impact` | `ess verify impact` |
  | `ess infra <operation>` | `ess infra infra <operation>` |
  | `ess import` | `ess infra import` |

  Two verbs share the name of their area. `ess generate --path …` is the flat spelling of
  `ess generate generate --path …`, and `ess infra diagnose …` of `ess infra infra diagnose …`.
  The `generate` area therefore offers the verb's five options beside its eight subcommands, and
  refuses the two written together — `ess generate --path X synthesize` says two things at once and
  exits 2, as it did before the area existed.

## [0.11.1] — 2026-09-04

### Changed

- **Every crate moved under the area it serves — `crates/<area>/<crate>/` — and no crate or binary
  was renamed.** `specify/` carries an authored system to a validated IR, `generate/` turns that IR
  into artifacts, `verify/` holds an implementation or a later revision to it, `infra/` is the
  separate bounded context over an observed cluster, and `edge/` is the `ess` binary and this
  repository's own tooling. Every `[package] name`, every `[workspace.dependencies]` key and the
  `ess` binary name are the bytes they were: nothing an adopter builds, links or runs changed, and
  `cargo metadata` names the same twenty-two packages. `ess-deployment` is under `generate/`
  because it depends on `ess-compiler` and `ess-realization` and on no `infra-*` crate.
- A workspace test now asserts both halves of that layout: every member sits under one of the five
  areas, and every literal `crates/<crate>/…` path this repository writes down — a fixture argument
  in `Taskfile.yml`, a source path a test reads, a path named in prose — resolves to something that
  exists. The paths that break on a move are the ones no compiler reads.
## [0.11.0] — 2026-09-03

### Added

- **A wrong-state branch that accepts rather than refuses: `refuses: false`.** `wrong_state:` could
  say one thing — the command refuses here, and reports this error — so a command that is
  deliberately idempotent had no way to be written down. An `EndCall` on a call that has already
  ended answers and does nothing, on purpose and documented; its specification claimed a refusal the
  code never makes, and that claim was filed as a defect before anybody read the code. A key
  rather than "leave `error:` out": a branch missing its error is a mistake the validator has caught
  since `wrong_state:` shipped, and making the omission mean *accepts* would turn every one of those
  mistakes into a silent claim. The generated scenario's id says which claim it carries —
  `…/accepts/EndCall` beside `…/refuses/CancelInvoice`.
- **`params:` on a view, and a `query_view` that carries them.** Most views are one answer the whole
  system shares. A call's position in a queue is not: it is per queue, and one ranked list of every
  queued call is a different thing from what the implementation can be asked. A parameter is read in
  the filter as `param.<name>`, so the predicate grammar needs nothing new; `params:` and the
  parameters the filter reads must be the same set. Synthesis binds each from what the arrangement
  settled — the scenario asks for the lane it just put the order in — and the runner refuses to send
  a request with a parameter it could not resolve, because a query with a made-up parameter reads a
  different set of rows and every assertion after it is about the wrong thing. `SemanticViewRequest`
  and the Go runner's `ViewRequest` gain `Params`.
- **`task release-status` checks that every pushed version tag is on `origin/main`.** See *Fixed*.

### Changed

- **A view's filter is now decided against what the arrangement settled, not only against the
  state.** The state was the only fact a synthesised scenario knew about the instance it had just
  created; `sets:` made the rest knowable in 0.10.0. Without this, `lane_id == param.lane_id` stays
  undecidable however well the parameter is bound, because the left side is the one nothing had
  answered. A filter over a field the scenario supplied is now decidable, so more views are asserted
  and fewer are refused as undecidable.

### Fixed

- **A release could be tagged on a branch that never reached `main`.** `task release-status` asked
  the remote for the tag list and GitHub for the release list, and neither says which line a commit
  is on — so `0.10.0`, tagged on `feat/outcome-sets-entity-fields` and never merged, reported
  "tagged and published" while `main` did not have a line of it. It is checked now, and `AGENTS.md`
  says to merge before tagging.

## [0.10.0] — 2026-09-03

### Added

- **`sets:` on a command outcome: which fields of the entity the branch determines, and from
  what.** The twin of `payload:`, pointed at the subject instead of an emitted event. Before it,
  nothing in the model related a command's input to the entity state it produced, so a generated
  scenario could find the row it had just created and say nothing about what was in it — an
  implementation that stored somebody else's amount passed. Validated like `payload:`: the field
  must exist on the entity, the source must be an input the command takes, and the types must be
  assignable or have a declared conversion.
- **A generated `contains` names the values the row holds, not only which row it is.** Read from
  `sets:` where the source is an input the scenario chose, the types do not cross a conversion, and
  the view projects the field at the entity's own type; left out rather than guessed at otherwise.
  Measured on the normative billing example, which now declares `sets:` on `CreateInvoice`: the
  deliberate negative-total fault was caught by 6 of 29 scenarios before and is caught by 13 after.
  It is a claim about a row this scenario made, so it holds on a target §8 permits to be shared.
- The documentation projection writes a sentence for `sets:` on every outcome that declares one.
- **The billing example declares an invariant over a top-level field of its own** —
  `reminder_count >= 0`, projected by `InvoiceById` so it can be decided. Nothing shipped here had
  that shape: the entity's other invariant is `total.amount >= 0`, which has a dot and parses the
  same either way, so the Go runner's left-operand defect below was invisible to every fixture.
- `cargo xtask schema [--check]` regenerates `schemas/generated/ess.schema.json` from
  `RawSpecFile`, and `task projection-check` runs it. The file was documented as drift-checked and
  was checked by nothing; the schema an adopter validates against had not moved since the model
  gained its last two constructs.
- **`ess conform synthesize --component <name>`: the suite one component can be held to.** A
  specification with two components obliges two implementations, and an implementation of one
  answers `ErrUnsupported` to every scenario about the other — which the runner reports as a skip,
  and a run with skips in it cannot say it passed. The scoped suite holds exactly the scenarios
  whose every command, event and view the component accepts, publishes or owns; the rest are
  printed as `outside:` with what they need, so they are visible somewhere other than by their
  absence. `SuiteProvenance.component` records the scope and is left out of an unscoped suite, so
  every existing suite is the bytes it was. The refusals are the whole system's, untouched.
  On a two-component model, a component can be held to the scenarios its own commands, events
  and views make answerable.
- **The emitted Go runner writes `ess-conformance-report/1`.** `ESS_REPORT_OUT=<file> go test`
  leaves the same closed document the Rust runner writes — specification, digest, implementation,
  status, counts, the non-passing scenarios by status — so `aep artifact evidence --from <file>`
  records a Go implementation's run without anybody typing a count. Before this the Go suite
  produced a `go test` exit status and nothing a workflow system could read. A skipped scenario
  makes the run `inconclusive`: a target that could not answer has not shown the answer. Recording
  a skip means the runner routes every `Skipf` through one helper that sets the status first, which
  is exercised here for the first time — no shipped fixture skips, so nothing before this release
  ran that path at all.

### Fixed

- **The emitted Go runner read the left-hand side of a comparison as a literal.** `Operand::parse`
  is documented for the *right* side — a bare word is a literal there, which is what makes
  `state == Bridged` name an enum variant — and the Go mirror put both sides through it. So an
  entity invariant over a top-level field of its own compared the *word*: `reschedule_count >= 0`
  asked whether the string `"reschedule_count"` is at least zero, which is Unknown and reported as
  a defect in the view, and `any: [{not: state == Bridged}, defined(agent_id)]` evaluated
  `"state" == "Bridged"`, which is false, so the `not` made the implication vacuously true and the
  invariant checked nothing. The Rust runner never had this: `parse_expression` puts the left side
  through `FactPath::new`. Found by the first run of a generated Go suite against an adopter.
- **`ErrUnsupported` from `ExecuteCommand` failed the scenario instead of skipping it.** Every
  other method's sentinel was honoured; this one was compared and then reported as an execution
  error. A command whose actor is the implementation itself has no caller a target can be, and a
  target saying so was being told its implementation is wrong. Every sentinel comparison now goes
  through `errors.Is`, so a wrapped one carrying the reason is recognised too.

### Changed

- `at` is still not synthesised, and the reason is now a different one. The values are known —
  `sets:` says where each row's ranking value came from — but nothing says a view holds only what
  the scenario running it put there, so naming the *first* row would be a claim about another user
  of the target. The gap table records which half is answered.

## [0.9.2] — 2026-09-03

### Added

- `ess build graph` renders the exact validated `ess-build/1` DAG and its independent release-unit
  outputs as deterministic Mermaid source, so adopter documentation can show the graph CI actually
  executes and refuse a hand-maintained diagram that drifts from it.

## [0.9.1] — 2026-09-03

### Fixed

- `ess project buildkit` emits source, cross-stage, and artifact Dockerfile `COPY` instructions in
  valid JSON form, so generated multi-output Dockerfiles are accepted by BuildKit.

## [0.9.0] — 2026-09-03

### Added

- Typed `ess-build/1`, `ess-runtime/1`, `ess-release/1`, `ess-stack/1`,
  `ess-stack-lock/1`, `ess-environment/1`, and `ess-deployment/1` formats establish the deterministic
  lowering seam from semantic systems to independently released Helm deployments. ESS projects
  `BuildKit` and chart inputs, verifies immutable executor evidence, and refuses unresolved
  stage-owned obligations; it still never builds, publishes, or applies anything.
- The `ess` CLI compiles build and runtime IR, verifies releases, resolves stacks from an
  explicit offline catalogue, projects `BuildKit` and Helm files, compiles environment deployments,
  and reports the exact component releases changed between two deployment documents.

## [0.8.0] — 2026-09-03

### Added

- **Physical realizations are typed data without changing `EssIr`.** An adopter-authored
  `ess-realization/1` binds one exact ESS system, version, and semantic digest to resolved
  components and actors, immutable implementation artifacts, typed runtime requirements, and local,
  loopback, or network entrypoints. `ess realization compile` emits deterministic
  `ess-realization-ir/1` and rejects stale locks, unresolved or out-of-subset references,
  incomplete implementation coverage, malformed placeholders, and inline secret arguments.
- `ess realization generate` projects the same resolved IR into a deterministic run-mode guide and
  supports `--check` for committed-document drift.

## [0.7.0] — 2026-09-03

### Fixed

- **A declared `order_by` was asserted against nothing.** Synthesis created at most one instance
  per scenario and a `ranked` expectation passes on fewer than two rows by design, so every
  ordering assertion a suite emitted was a no-op: an author declared an order, saw scenarios
  generated, saw them pass, and was covered by nothing. Scenarios that assert an order now arrange
  a second row through declared command outcomes, differing on the ranking keys. Measured on an
  adopter's model: 11 ordering assertions, 0 of them running against two rows before, 11 after.
  Where a second row cannot be arranged the order is refused (`ESS-SYNTH-014`) and not asserted.

### Changed

- **`ess-conformance/2`.** The expectation vocabulary grew, and the emitted Go runner reports an
  expectation it does not know as a *failed scenario* — a wrong verdict about an implementation,
  caused by the age of the tool reading the suite. A reader that checks the format first refuses
  the document instead. Both `1` and `2` are read: a `1` suite means in `2` exactly what it meant.

### Added

- A `counts` view expectation, asserting how many rows a view holds. Synthesis writes only a floor,
  and only from two up: a target may be shared, so "exactly N" is a claim about every other user of
  it, and "at least one" is what `contains` already says. Both bounds are in the vocabulary.
- An `at` view expectation, asserting what sits at a position. Both runners read it and both refuse
  it on a view that declares no order. **Synthesis does not yet emit it**: nothing in the model
  relates a command's input to the field a view ranks by, so choosing a position would be matching
  on a shared field name. The construct that would license one is named in the gap table.

## [0.6.0] — 2026-09-03

### Changed

- **`--kind site` writes a website, not inputs for one.** It used to emit markdown with frontmatter
  and a sidebar list, leaving an adopter to run a static site generator over it — measured on the
  one that did: `npm ci` plus a webpack build peaking at 3931 MiB, killed twice by a CI runner, to
  render seven pages of prose that were already written. It now writes the pages as HTML with
  navigation, a stylesheet and a diagram renderer beside them, so publishing a specification is one
  command and needs no Node. **An adopter consuming the old markdown output must change.**
- The documentation projection is built as an `ess-docs/1` document and rendered, rather than
  written as markdown directly. The markdown a repository reads is unchanged, byte for byte, and
  the documentation of every example is now pinned and compared to keep it so. The point of the
  layer is that the site renderer reads the same document instead of parsing the markdown back —
  which is what it had to do before, scanning for a heading to recover a title it had just written.
- The site's stylesheet and its vendored Mermaid bundle stay out of the committed projection
  sample. Neither derives from a specification, and the bundle alone is 3.5 MB.

### Added

- `--kind docs-ir` writes the `ess-docs/1` document as JSON, so a presentation layer of your own
  needs nothing from this crate.
- `--kind site` opens on the `README.md` beside the specification, and takes
  `--include <page-id>=<path>` for any number of pages beside the generated ones — a plan board
  another tool rendered, a runbook. Both are markdown somebody wrote, read into the document and
  styled like every other page. Raw HTML in them is dropped rather than passed through: a generated
  site that embedded it would inherit that markdown's scripts and its styling.

## [0.5.1] — 2026-09-03

### Fixed

- **The browser lab runs again.** `CreateInvoice` took an `account_id` from 0.5.0 and the lab's
  script did not send one, so the module refused the first command of the run —
  `{"kind":"undecodable","at":"input.account_id","expected":"a value","found":"nothing"}` — and
  `task site-build` failed after the tag was cut. The script now names the account its invoices
  belong to, which is the caller's to name because `billing.invoice.Account` declares it `owns`
  them `via account_id`.
- The lab read the identity for the next command out of the *first* entity in the catalogue, which
  was the invoice only for as long as the invoice was the only entity. `billing.invoice.Account` is
  declared above it, so `InvoiceCreated`'s `account_id` was taken for the new invoice's id and the
  next command was issued against an account. It now reads the identity of the entity the taken
  outcome `creates:`.
- `website/src/pages/lab/_source.ts`, the lab's committed copy of `examples/billing/domains/invoice.yaml`,
  was not refreshed for 0.5.0, so every line the left panel highlighted was off by the relation's
  own lines. Refreshed — and a stale copy is now a red gate rather than a wrong panel:
  `task site-lab` compares the two.
- `examples/billing-web/smoke.mjs` asserted the pre-relation input list and sent the pre-relation
  input; it is run by no task, which is why nothing caught it. Same fix, and it passes.
- The documentation pages that quote the command were carrying its old shape:
  `specification-to-contracts.md` said three values are chosen where there are now four and quoted
  a JSON Schema "in full" that was missing `account_id`, and `write-a-specification.md` showed the
  payload block without its first line. Both are the generated files again.

## [0.5.0] — 2026-09-03

- **An entity declares what it owns and what it references.** `relations:` on an entity names a
  relation, its kind (`owns` or `references`), the entity at the other end, how many of it there
  are (`one` or `many`), and the field that carries it. It is declared on the source and nowhere
  else: the reverse direction is a lookup, and a second declaration is a second thing to keep in
  step. Previously an ownership was a typed id field on the child plus an invariant somebody
  remembered to write, which is prose to every projection and refusable by nothing.
- `ess validate` refuses five things a relation can get wrong: a target that is not a declared
  entity, a `via` field the carrying entity does not have, a `via` field typed as anything but the
  identity the design requires — `Optional<…>` or `List<…>` where the cardinality says so — a second
  entity claiming to own one that is already owned, and two relations claiming one field. Each is an
  existing `ValidationCode` with a hint naming what to write instead, and each has a test that
  breaks it on purpose.
- **One extension key, `x-ess-relation`, carries a relation into every projection**, on the property
  that carries the field. The JSON Schema projection gains a document per entity,
  `schema/entities/<name>.schema.json`, because an entity was previously rendered by the
  documentation and by nothing a tool reads; the `OpenAPI` projection publishes the same shapes under a root
  extension, `x-ess-entities` — no path, no method, no query parameter — and adds a `$ref` to the
  schema of what the property identifies, which that document has and a self-contained schema
  document does not. An extension rather than `components.schemas` because that table is what
  `ess import openapi` reads back, and an entity's shape reaches a `Map` and a tagged union, which
  the adapter's subset does not carry: publishing them there made this repository's own adapter
  refuse the document it had generated. The synthesised Rust names the relation in the carrying field's doc comment rather than as a
  typed field: the specification describes, and nothing generated here has a store to navigate with.
- `examples/billing` carries one of them — `billing.invoice.Account` owns many
  `billing.invoice.Invoice`, by the invoice's `account_id` — so the pattern an adopter is pointed at
  is validated, compiled and projected rather than described. `CreateInvoice` takes the account and
  `InvoiceCreated` announces it, because an owner nobody named is an owner the implementation
  invented.
- The committed `generated/` tree is regenerated, which also lands 0.4.0's documentation filenames:
  `docs/index.md` and `docs/domains/billing-invoice.md` replace the `README.md` and dotted names the
  tree still carried. `schemas/generated/ess.schema.json` is regenerated from the Rust types, which
  additionally publishes the `order_by:` and quantifier constructs 0.4.0 added and the file had not
  caught up with.

## [0.4.0] — 2026-09-02

- **The documentation projection writes different filenames.** `--kind docs` now writes `index.md`
  rather than `README.md`, and `domains/queue-routing.md` rather than `domains/queue.routing.md`: a dot
  in a path segment makes a static file server read the name as having an extension, so every one
  of those pages was unservable behind GitLab Pages and an adopter carried a rename pass of their
  own. Committed output moves once; the links inside it move with it.
- Add `forall:` and `exists:` to the predicate language, quantifying an invariant over a `List` or
  a `Map`. A collection publishes its size as `<path>.count`, so no existing fact source changes to
  gain them, and one nobody observed evaluates to `unknown` rather than to the vacuous truth an
  empty one gives. Quantifying over anything that is not a collection is refused as
  `type_mismatch`.
- Add `order_by:` to a view, so a view named for a position says something about position.
  Generated conformance scenarios assert it on adjacent rows; a key the view does not project is
  refused, because a rank over a field nobody can read is a promise nothing can check.
- Add `ess conform synthesize --target go`, which writes a Go test package — the runner, a
  three-valued predicate evaluator and the suite — so an implementation in Go is held to the
  specification by `go test`. Previously `conform run` reached only the reference targets in this
  workspace, and an adopter's suite was regenerated on every model change and never executed.
- Add `refs:` to commands, outcomes, bindings and components, written `provider:key`, so a
  construct can name the ticket or incident that explains it. `Conversion.because` was the only
  prose field in the model, and everything else went into YAML comments no projection reads.
- Add `ess generate --kind site`: the documentation with frontmatter and a sidebar, for publishing
  as a static site.
- Print the refusals `conform synthesize` finds instead of counting them. A count says something is
  unchecked without saying what.
- Introduce `ess-docs/1`, an internal document representation between the model and the pages, with
  the markdown projection as one renderer of it. No output changes; the documentation of every
  example is pinned byte for byte and compared.

## [0.3.0] — 2026-09-01

- Add reusable named struct `shape` declarations for views, preserving expanded checked fields in
  compiler IR while OpenAPI reuses one component schema through `$ref`.
- Expose the compiler-owned semantic source digest on `EssIr`, so downstream builders and
  provenance records bind to one canonical implementation.
- Expose the exact versioned browser catalog through `ess_synth::web::browser_catalog`, so service
  generators and documentation hosts consume the same document as the ESS browser target.

## [0.2.1] — 2026-09-01

- Restore the extracted `schema-contract` command surface under `ess schema`: offline validation
  against an explicit schema registry and deterministic TypeScript projection with byte-check mode.
- Document and gate both commands so consumers no longer depend on the retired repository's CLI.

## [0.2.0] — 2026-09-01

- Make `ess-conformance-report/1` the only ESS conformance handoff and remove the legacy
  workflow-shaped evidence, producer, provenance, and verifier API. AEP adaptation now lives only
  in AEP's optional adapter.
- Use the canonical `ess` command in newly generated provenance guidance and current engineering
  documentation. Persisted ESS and infrastructure IR envelopes remain version 1.

## [0.1.1] — 2026-09-01

- Publish the extracted ESS adopter documentation and browser lab at the standalone ESS Pages
  site, with commands, links, and regeneration guidance written for the canonical `ess` CLI.

## [0.1.0] — 2026-09-01

- Extract ESS, infrastructure modeling, schema contracts, generators, conformance, examples, and
  suites into a standalone repository with no AEP dependency.
- Add the canonical `ess` command and explicit import/project adapter contract.
- Add typed OpenAPI service-interface import, deterministic projection, coverage reporting, and
  semantic round-trip checks for the adapter's declared subset.
- Import the Kubernetes credential-edge scanner with pre-write Secret sanitization.
- Publish `ess-conformance-report/1` for optional workflow-side evidence adapters.
