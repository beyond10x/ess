---
format: aep.planning-md/3
id: story:a-command-with-no-subject-of-its-own-writes-one-row-per-element-of-an-input-list
kind: story
status: draft
title: A command with no subject of its own writes one row per element of an input list
summary: 'An affects: entry with each: needs one existing row the outcome moves or updates (ESS-COMMAND-005); a file import with no row to change cannot be one all-or-nothing command (downstream request, 2026-11-29)'
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:feature-request-459
- informed_by: story:each-entry-moves-the-rows-its-elements-name
- informed_by: story:an-each-write-may-take-repeated-identities-in-list-order
revision: 7
---
## Need

A downstream component (written against 0.99.9, 2026-11-29) imports a file: one command takes a list and must create one new row per item, all or nothing. It has no row to change: "one command cannot create one new row per item of a list input unless it also changes an existing row, so a CSV import cannot be one all-or-nothing command (no parent row to change)."

Reproduced on 0.99.22 and 0.99.9 with a neutral model (an `Item` entity, an `ImportItems` command taking `lines: List<Line>`, a `Line` struct of an item identity and a label; the same model at `ess/38` and at `ess/37`):

- The form that writes one row per element is an `affects:` entry (`ess/23`, 0.54.0): `affects: [{entity: Item, each: {in: input.lines, as: line}, instance: line.item_id, sets: {label: line.label}}]`. Each element updates the row its identity names if one is held and creates it in the entity's initial state if not; a refused run writes none (`website/docs/guides/specify/selection-effects.md`, "Write one record per element of an input list").
- On an outcome with no subject, one that only declares `affects:`, `ess specify validate` refuses `ESS-COMMAND-005` (`missing_declaration`): "outcome `imported` declares an `each:` entry in `affects:` and no subject; an entry writing one row per element of an input list is admitted beside one subject that the branch moves or updates"; help: "a command with no subject of its own cannot write one row per element in this cut".
- On an outcome that `creates:` a row of its own beside the entry: `ESS-COMMAND-009` (`unsupported_construct`): "outcome `imported` creates its subject and declares `affects:`; a secondary effect is admitted beside `moves:` and `updates:`, and, from ess/23, `deletes:`, whose subject exists before the outcome".
- On an outcome that `preserves:` a row: the same `ESS-COMMAND-009`, "preserves its subject".
- Valid: the entry beside `updates:` of an existing row (here a batch row the command also writes a field of), preceded by a separate command that creates the batch row. It validates, synthesizes (3 scenarios) and the interpreter runs it on 0.99.22 and 0.99.9; with `repeated: last_wins` (`ess/35`, 0.89.0) and no `distinct:` refusal all 3 scenarios pass, and with a `distinct:` refusal the refusal's scenario fails (see `story:a-refusal-scenario-of-a-command-writing-one-row-per-list-element-reads-the-rows-absent-after-a-run-that-accepted-them`, filed with this story).

The design page names the limit: `docs/design/set-effects-over-filtered-instances.md` § "One row per element of an input list": "`affects:` sits beside one subject (`moves:` or `updates:` with `instance:`), so a command with no subject of its own is refused with `missing_declaration` naming the `each:` entry; admitting `each:` as an outcome's own set subject is a labelled follow-up, not this cut" (`crates/specify/ess-domain/src/command/set_effects.rs`, "an outcome whose own subject is the list is not part of this cut"). No story held that follow-up before this one (searched: `each`, `bulk`, `per element`, `per item`, `list input`, `import`, `no subject`).

The requester proposed no syntax beyond the sentence quoted above.

## Outcome

Open under BC-D1. An outcome with no subject of its own writes one row per element of an input list: validation admits it, synthesis witnesses it, and the interpreter, the diff and every target handle or refuse it by name. The all-or-nothing rule is the one `affects:` already has: a refused run writes none of the rows.

## Acceptance

Re-derived for BC-D1 = B, BC-D2 = B and BC-D3 = A on 2026-11-29, from `## Design check (2026-11-29)`. The rows written for option A (the `affects:` entry on a subject-less outcome) are dropped; revision 4 of this story holds them.

The form: an outcome with `creates: <E>`, `each: {in: input.<list>, as: <x>}` and `instance: <x>.<member>` (a member holding `E`'s identity type), whose `sets:` may read `<x>.<member>` and `input.`. It compiles to a new list-keyed set subject on the `instances:` pattern: `Outcome.subject` is `None`, and the created rows are the set.

1. Red first, `crates/specify/ess-domain/tests/set_effects.rs`: at the BC-D3 format the neutral model of `## Need` with this outcome (no row to change) validates; the IR carries the list-keyed set subject beside `SetSubject`/`ResolvedSetSubject`, and `Outcome.subject` is `None`. The refusals `ESS-COMMAND-005` ("… and no subject") and `ESS-COMMAND-009` ("creates its subject and declares `affects:`") no longer answer this form.
2. Below that format the same document is refused `unsupported_format_version` naming it, at the `each:` key, alone; a document without the form keeps its IR bytes and digest at every format.
3. Refused by name, each with its code and path: `subject.<field>` in a `sets:` or `payload:` source and `when_subject:` on such an outcome (they read one row); `each:` beside `where:`; `instance:` that is not a member of the element or not of `E`'s identity type; `affects:` or `instances:` beside it (one set subject per outcome); a list with no declared `distinct:` over the member, and `repeated: last_wins` (create-only has no last row to keep).
4. The interpreter creates one row per element in `E`'s initial state with the outcome's `sets:`, publishes the outcome's per-row events once per created row with its identity, and checks each row at rest. An element whose identity is already held refuses the whole run, and the run writes none of the rows ("creation never replaces it"); an empty list writes nothing.
5. Synthesis writes a new family beside `set_scenario`: new rows, a held identity refused with no row written, an empty list, a decoy row the list does not name left unchanged, and a refused run that writes none. An interpreter that writes only the first row, writes the rows of a refused run, or replaces a held row fails it.
6. Entity Runtime lowering and the generated Rust, Go, Web and Clap targets refuse the form by name (new arms at the sites of item 9 of the design check); generated docs name it; `ess verify diff` reports adding or removing it as `outcome-set-effect-changed` carrying `each`.
7. `docs/design/set-effects-over-filtered-instances.md` replaces "a labelled follow-up, not this cut" with the section for the form, `docs/design/language-grids.md` gains its sentence under the effect rows, and `website/docs/guides/specify/selection-effects.md` gains the example; a test in `set_effects.rs` names a missing heading or phrase.
8. Every new test runs in 60 s or less.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** One command that creates N rows from a list, all or nothing, where no existing row is a natural subject: a file import, a cart's lines, a set of measurements recorded in one call. Reproduction and refusals above. The requester's proposal is theirs; the need is one outcome whose only effect is the rows its list names.
2. **Class: gap in this cut, with an idiom.** The entry exists and is documented; its rule "beside one subject" is a stated limit (`docs/design/set-effects-over-filtered-instances.md`). A row the command also updates answers the need and is a fact of the domain whenever the import is itself a thing (a batch, a job, an audit row); where it is not, the model carries a row that exists only to be touched.
3. **Already expressible?** Yes with a parent row, as listed in the Need: two commands (one creates the parent, one updates it and writes the rows through the entry), both validated, synthesized and run, with `distinct:` or `repeated: last_wins`. Not without one: `ESS-COMMAND-005` (no subject), `ESS-COMMAND-009` (`creates:` or `preserves:`). Another way: a binding that triggers a creating command per published event is a cross-domain delivery with its own failure policy per event, so it is not all-or-nothing (`website/docs/guides/specify/selection-effects.md` states "atomicity across domains is not part of the specification"). The idiom keeps the checked figure in the specification (the rows are in the model and the suite reads them), so the parent-row form is a valid answer where a parent exists, and the request stays open for the case where none does.
4. **Fit.** `docs/design/language-grids.md` holds the effect rows `instances:` / `affects:` `where:` and `sets:` under `instances:` / `affects:` (grid R); the decision is about the outcome's subject, not a cell of those rows, so that page gains a sentence under them. It opens or refuses the whole position: a subject-less outcome for every form of `affects:` (`where:`, `moves:`, `deletes:`, `each:`), not the `each:` form alone. Options are in BC-D1. It reuses `each:` and `instance:` as they are, adds no grammar to the entry, and composes with `distinct:`, `repeated: last_wins` and `where:` inside `each:` (`ess/27`, `ess/35`). Targets: the interpreter, synthesis and `ess verify diff` take it with the entry they already have; generated code and Entity Runtime refuse the entry today (`generated-rust-and-go-behaviours-apply-an-affects-each-entry-updating-a-held-row-and-creating-a-missing-one`, draft) and refuse this form with it.
5. **Second adopter.** A ledger that records the lines of one posted document in one call, and an inventory count that stores one row per scanned item; each is a list in, rows out, no document or count row to change when the list itself is the unit. Both are a parent row today.
6. **Cost.** One source format by policy 2 (the newest open format when it lands; `ess/38` is open and accepting constructs, `story:the-specification-format-ess-38-is-open-as-the-newest-reads-and-compiles-every-specification-exactly-as-ess`), one relaxed refusal for the entry (`ESS-COMMAND-005`), the one-thing rule of `subject_of` read as "zero or one subject" for an outcome whose entries all carry `each:`, one more synthesis family without a subject row (no arranged parent), one diff classification (an existing one), and the documents in Acceptance 6.
7. **What else was considered.** Change nothing (the parent row; costs a row that exists to be touched); B, `creates:` with `each:` on the outcome itself, create-only (a held identity refused), costs a second spelling for rows written by an `affects:` entry and a new create-only rule (BC-D2 B reaches the same rule on the entry); C, a command-level "list" input flag, which costs a second iteration construct beside `each:`.

## Decisions

- **BC-D1, where a bulk create sits.**
  - A (recommended): the existing `affects:` entry with `each:` is admitted on an outcome that declares no subject; the outcome's effects are the entries and its events. Reuses `each:`, `instance:`, `distinct:` and `repeated:` unchanged, and one refusal is relaxed. Costs the zero-subject reading of the one-thing rule and a synthesis family with no subject row.
  - B: `creates:` with `each:` as the outcome's own subject. Costs a second spelling next to the entry, and a create-only rule that the entry does not have.
  - C: change nothing; the parent row stays the answer and the guide names it. Costs a row that exists to be touched where the import is not a domain thing.
- **BC-D2, an element naming a held row.** A (recommended): the entry's rule, update it (an upsert, as `each:` is documented); an import that must refuse a held identity is B. B: refuse on a held identity (create-only), which adds a mode to the entry. Recommended A: one meaning of `each:` everywhere.
- **BC-D3, the format.** A (recommended): the newest open format when this lands (`ess/38`), policy 2. B: no format, which leaves a document using it refused below the release that added it with no format to say so.
- Recommended at drafting: A, A, A. Decided 2026-11-29: B, B, A (below). Nothing is built before the check owed below is done.
- **BC-D1 decided: B, by the owner, 2026-11-29 about 23:2x CET, relayed by the operator session.** Option text: B: `creates:` with `each:` as the outcome's own subject. Costs a second spelling next to the entry, and a create-only rule that the entry does not have. The owner, typed in the operator session: "whats the cleaner change, not the faster one - i need clean stuff, and correct stuff" and "i guess given my last statement you can pick the right one"; the operator session picked B. Consequence: the created rows are the outcome's own subject, so the rule "every outcome has its own subject" stays, with no zero-subject case; the `affects:` entry on a subject-less outcome (option A) is not built.
- **BC-D2 revised: B, 2026-11-29, on BC-D1 = B.** Option text: B: refuse on a held identity (create-only), which adds a mode to the entry. Reason: B's create-only rule implies it: an outcome that `creates:` its subject refuses an element that names a held identity, so the recommendation of A (update it, an upsert) no longer applies. The earlier entry "BC-D2 decided: A, taken on the default" of the same day is replaced by this one.
- **BC-D3 decided: A, 2026-11-29, taken on the default under the operator's word of 2026-11-29.** Option text: A (recommended): the newest open format when this lands (`ess/38`), policy 2. Inside the design: the format policy already says it. Unchanged by BC-D1 = B.
- **Check owed before building.** Under B the outcome's subject is a list of rows, not one row. Before any implementation, a check that B breaks no other invariant is owed: the single-row subject assumptions in synthesis (one subject row per outcome scenario), in the interpreter (one subject per step) and in events (an event's subject is one row). Implementation does not start until that check is done and recorded here.

## Owed lines

Owed to the requester of bulk create (2026-11-29, a component written against 0.99.9): the id is owed to the requester, this story (draft, open under BC-D1), with the answer: possible today only beside an existing row the command updates (`affects:` with `each:`, `ess/23`, 0.54.0; a command with no row to change is refused `ESS-COMMAND-005`, a creating or preserving branch `ESS-COMMAND-009`); the story asks that an outcome with no subject may write one row per element. Not sent from the store.

## Scope

- inferred: `crates/specify/ess-domain/src/command/set_effects.rs` (the refusal and the subject rule)
- inferred: `crates/specify/ess-domain/src/command.rs` (`subject_of`)
- inferred: `crates/verify/ess-conformance/src/synthesize/set_effects.rs`, `crates/verify/ess-conformance/src/interpret/execute/set_effects.rs`
- inferred: `crates/verify/ess-diff/src/delta.rs`
- inferred: `crates/generate/ess-entity-runtime/src/subset.rs`
- cited: `docs/design/set-effects-over-filtered-instances.md`, `docs/design/language-grids.md`
- tests: `crates/specify/ess-domain/tests/set_effects.rs`

## Source

A downstream component's request of 2026-11-29 (written against 0.99.9): a file import as one all-or-nothing command with no existing row to change. Refusals and valid forms observed on 0.99.22 and 0.99.9.

## Design check (2026-11-29)

The check owed under `## Decisions` is done (2026-11-29), read-only on `main`; the cited lines were checked again at `7d3c8e4f28`. Its result, quoted with each file and line:

1. Breaks: B as a `Subject{Creates}` breaks the `creates:` identity rule. Its identity is minted by the target and read from one event field (`crates/specify/ess-domain/src/command.rs:1100-1106`, `crates/specify/ess-compiler/src/ir.rs:836`), but under B each identity comes from an element; `take` refuses `(Creates, Supplied)` (`crates/verify/ess-conformance/src/interpret/execute.rs:2284-2287`).
2. The rule "every outcome has a subject" does not exist: `Outcome.subject` is optional on purpose (`crates/specify/ess-domain/src/command.rs:2617`). `subject_of` allows zero or one subject (`command.rs:8301`, `:8349`). `instances:` already leaves `subject` as `None` and carries a set subject instead (`crates/specify/ess-domain/src/command/set_effects.rs:587`).
3. So B is not one subject row. It is a set of rows of one entity, like `instances:`. `SetSubject` and `ResolvedSetSubject` need a required filter and allow only moves, updates or deletes (`crates/specify/ess-domain/src/command/set_effects.rs:231-245`, `crates/specify/ess-compiler/src/ir.rs:1066-1078`). B needs a new list-keyed variant, and the refusal "a creation … selects none" changes (`command/set_effects.rs:622`).
4. Code that assumes one created row: `created`/`touched` are a single `Option` (`crates/verify/ess-conformance/src/interpret/execute.rs:2269-2282`). `emit` publishes the created identity once (`execute.rs:3053-3060`, `:3104`). `at_rest` checks one key (`execute.rs:2376`). Synthesis captures one instance (`crates/verify/ess-conformance/src/synthesize.rs:6268-6282`, `crates/verify/ess-conformance/src/scenario.rs:2653`). `drivers()` reads only `outcome.subject` (`crates/specify/ess-compiler/src/ir.rs:3745-3760`). B needs per-row events and rest checks, which exist today only for `instances:` (`crates/verify/ess-conformance/src/interpret/execute/set_effects.rs:128`).
5. `subject.<field>` and `when_subject:` read one row (`crates/specify/ess-domain/src/command/set_effects.rs:72`). Under B they read nothing and must be refused. The outcome's `sets:` apply to every row, as they do under `instances:` (`crates/specify/ess-compiler/src/ir.rs:1060-1063`).
6. Validation. A relaxes one arm (`crates/specify/ess-domain/src/command/set_effects.rs:1160-1171`). B adds a new key form, a new set subject, a held-identity refusal, and per-row events beside `PerRowEvent` (`command/set_effects.rs:249`).
7. Synthesis. A gives `affects_segment_on` a subject-less path; today it requires a subject and arranges a second one (`crates/verify/ess-conformance/src/synthesize/set_effects.rs:3027-3043`, `:3474-3476`). B needs a new family beside `set_scenario` (`:2211`): new rows, a held identity refused, an empty list, a decoy, and a refused run that writes none (`:4116`). It cannot reuse the held-row and `carry` witness (`:3360`, `:3556`).
8. Interpreter, and any runtime that mirrors it. A skips `subject()` (`crates/verify/ess-conformance/src/interpret/execute/set_effects.rs:81`, `:450`); `elements()` stays as it is (`:292-312`). B adds a new loop that creates only and refuses atomically on a held identity, the way single `create` does (`crates/verify/ess-conformance/src/interpret/execute.rs:2170-2177`). It also adds per-row events, `at_rest` per row and `Changed`.
9. Generated targets. A changes nothing: `crates/generate/ess-synth/src/determined.rs:1912-1914` already marks a subject-less `affects:` as owed, and `crates/generate/ess-entity-runtime/src/lib.rs:1802` already refuses it. B needs new arms at `determined.rs:198-203`, `lib.rs:1792`, `crates/generate/ess-gen/src/docs.rs:1555` and `crates/generate/ess-synth/src/plan.rs:722`.
10. Invariants. A breaks "an `affects:` entry is a secondary effect beside one subject" (`crates/specify/ess-domain/src/command/set_effects.rs:515`). B as a set subject breaks nothing: it follows the `instances:` precedent, and create-only matches `creates:` ("creation never replaces it", `crates/verify/ess-conformance/src/interpret/execute.rs:2175`).
11. Size: A is smaller, about one validator arm, one synthesis path and one interpreter branch, with no change to the targets. B touches the domain, the IR, synthesis, the interpreter, events, the targets and the docs.
12. Recommendation: build B as a new set subject (`Outcome.subject` stays `None`, on the `instances:` pattern), not as a `Subject{Creates}` with `each:`; that way it breaks no invariant.

What this settles:

- B is built as a new set subject on the pattern of `instances:`: `Outcome.subject` is `None`, and the created rows are keyed by the list. Built as `Subject{Creates}` with `each:`, it would break the `creates:` identity rule (item 1).
- `subject.<field>` and `when_subject:` are refused under B; the outcome's `sets:` apply per row (item 5).
- The consequence line of BC-D1 above ("the rule 'every outcome has its own subject' stays, with no zero-subject case") rests on a rule that does not exist (item 2). Under B the outcome has no single subject; its set subject is the created rows. BC-D1 = B itself is unchanged.
- the operator session agreed (2026-11-29).
- The acceptance rows are re-derived for B under `## Acceptance` (2026-11-29).
