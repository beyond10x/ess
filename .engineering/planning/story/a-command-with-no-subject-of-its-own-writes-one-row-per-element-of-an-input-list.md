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
revision: 4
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

Superseded in part by BC-D1 = B (Timo, 2026-11-29): rows 1 to 6 below were written for option A (the `affects:` entry on a subject-less outcome with BC-D2 A, an element naming a held row updates it). They are re-derived for B before implementation: `creates:` with `each:` as the outcome's own subject, create-only, an element naming a held identity refused (BC-D2 B), BC-D3 A, and the check owed under `## Decisions` done first. The rows are provisional until then and are not an acceptance for B.

Provisional until the check owed under `## Decisions`; for A (the entry on a subject-less outcome) with BC-D2 A (an element naming a held row updates it, as today):

1. Red first, `crates/specify/ess-domain/tests/set_effects.rs`: at the format named under BC-D3 the neutral model with an outcome that declares `emits:` and one `affects:` entry with `each:` and no subject validates; the refusal text "an entry writing one row per element of an input list is admitted beside one subject" no longer appears for it.
2. Below that format the same document is refused `unsupported_format_version` naming it, at the entry, alone, and a document without such an outcome keeps its IR bytes and digest at every format.
3. Still refused by name, each with its code and path: a subject-less outcome with an `each:` entry beside `where:` (`conflicting_declaration`, as today), and one without `instance:` or without a declared `distinct:` or `repeated: last_wins` (`missing_declaration`).
4. Synthesis writes, for the subject-less outcome, the scenario the entry already has (a held row, a new row, an empty list, a decoy, exactly one row per identity, each refusal writes none of the rows) without a subject row, and the interpreter passes it; an interpreter that writes the rows of a refused run, or the first row only, or updates and never creates, fails it.
5. Entity Runtime lowering and the generated Rust, Go, Web and Clap targets refuse the form by name, as they refuse the entry beside a subject today; `ess verify diff` reports adding or removing the entry on a subject-less outcome as `outcome-set-effect-changed` carrying `each`.
6. `docs/design/set-effects-over-filtered-instances.md` replaces "a labelled follow-up, not this cut" with the section for the form, and `website/docs/guides/specify/selection-effects.md` gains the example; both read by a test in `set_effects.rs` that names the missing heading or phrase.
7. Every new test runs in 60 s or less.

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
- **BC-D1 decided: B, by Timo, 2026-11-29 about 23:2x CET, relayed by host-operator.** Option text: B: `creates:` with `each:` as the outcome's own subject. Costs a second spelling next to the entry, and a create-only rule that the entry does not have. Timo, typed in the host-operator session: "whats the cleaner change, not the faster one - i need clean stuff, and correct stuff" and "i guess given my last statement you can pick the right one"; host-operator picked B. Consequence: the created rows are the outcome's own subject, so the rule "every outcome has its own subject" stays, with no zero-subject case; the `affects:` entry on a subject-less outcome (option A) is not built.
- **BC-D2 revised: B, 2026-11-29, on BC-D1 = B.** Option text: B: refuse on a held identity (create-only), which adds a mode to the entry. Reason: B's create-only rule implies it: an outcome that `creates:` its subject refuses an element that names a held identity, so the recommendation of A (update it, an upsert) no longer applies. The earlier entry "BC-D2 decided: A, taken on the default" of the same day is replaced by this one.
- **BC-D3 decided: A, 2026-11-29, taken on the default under host-operator's word of 2026-11-29.** Option text: A (recommended): the newest open format when this lands (`ess/38`), policy 2. Inside the design: the format policy already says it. Unchanged by BC-D1 = B.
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
