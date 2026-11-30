# Bounding the related-row witness search in synthesis

Status: decided, 2026-11-30. D is the chosen option and is implemented in `with_row_where`
(`refused_whatever_input`, see [Decision](#decision)). A, B and C are not. The measurements below come from release builds
of 0.99.25's integration branch with counters added; those builds were not committed.

## The problem

A downstream specification of 17 domains does not synthesize. On 0.99.23, and on the base of
0.99.25, the process passes a 6 GiB memory cap after 275–292 s and is killed. Resident memory
grows with every command synthesized: 1.66 GB at 56 s, 2.8 GB at 110 s, 3.9 GB at 154 s and
5.0 GB at 198 s.

The smallest unit that grows is one command. It creates a record and guards on related rows
through three inputs:

- two `exists: false` branches;
- a predicate that compares a stored field of the related row with the input
  (`owner_id != input.owner_id`);
- a state predicate;
- an `exists: true` row-set refusal.

The related rows sit at the end of a chain of five entities, each created under the one before
it. Synthesized alone with `--jobs 2`, the command takes 141 s and peaks at 2.09 GB. Five of its
six outcomes are refused.

The command is synthesized in three readings: two caller readings run in parallel, then the whole
reading. In each reading the command's related-row searches (`with_row_where`) run as follows:

| measured per reading | value |
|---|---|
| related-row searches (`with_row_where` calls), its own and those of the creators it arranges | 314 |
| per-row witness searches run (`searched_inputs`; `SearchedOnce` answers the rest) | 73 |
| distinct questions among them | 67 |
| time in those searches, of the command's 26–39 s | 11–14 s |

Over the three readings there are 921 per-row searches, and they take 65.9 s. 181 of them, taking
65.5 s, come from one creator two levels down the chain, which arranges its own related row. Its
searches take 371 ms at the median and up to 935 ms. Each answer holds about 83 candidate inputs:
12,750 in 154 guard sets are held for that creator. The per-row searches of every other command
together take under 0.4 s.

That creator's goal is offered 880 related rows in each reading. 20 accept: on them, the taking
input stands at position 63 of 186 on average. The other 860 are refused only after every
candidate is tried on them, 160,040 inputs in all.

A CPU profile of the unrevised build agrees: 62 % of samples are in the witness search, and 44 %
of all samples are in the per-row search of `with_row_where`. The memories that make a repeated
search cheap hold everything for the whole synthesis. At 144 s and 2.4 GB on the whole reading,
they held 14,145 created rows, 12,046 witness answers and 4,647 made rows. 1,678 of the unit's
1,985 created rows come from one creator, a leaf entity, with distinct inputs.

### Why the work multiplies

`with_row_where` arranges a related row and an input that together select the branch. The row
search (`subject_fact::search_under`) offers the goal every fresh row of a depth, up to 64 nodes.
It keeps the best-ranked row the goal accepts, and ties go to the earlier row. For each row,
`searched_inputs` grounds the row/input comparisons on the row's stored values
(`subject_fact::grounded`). It then asks the witness search for candidate inputs over the
command's input guards, those grounded comparisons and the grounded comparisons of the rows
beside, at the distinction of the arrangement. The goal then decides every candidate on the row
until one takes.

The measured questions of the expensive creator differ in three ways:

- the distinction of the arrangement, about 60 values;
- the grounded literal of the related row, one enum field with 9 values;
- the identity of a row beside, 2 values.

With the distinction left out, 126 distinct questions become 34. Each arrangement in the chain
gets a distinction block of its own (rule 5 of `witness.rs`: a second instance is a second
witness). So the same question is asked once per arrangement that reaches the creator, and each
level of the chain multiplies the arrangements below it. A row that no input takes is decided
against the whole candidate list, and 98 % of the rows offered are such rows.

### Ruled out before this page

Three narrower changes were measured on the same unit and dropped:

- Scoping the memories to one command. Of the answers given from memory, 20–25 % come from an
  earlier command. Witness answers: 28,387 from the same command, 9,888 from an earlier one.
  Created rows: 4,482 and 2,442.
- Skipping a row whose profile was already met. Making the duplicates costs 2.0 s of the 44 s the
  unit's outcomes take.
- Stopping at the first accepted row in rank order. A refused outcome accepts no row, so it gains
  nothing there, and the change moves which row, input, first refusal and cut are reported.

## What synthesis promises

Any change here keeps the following promises, or states which one it changes.

1. **One model, one suite.** A witness value is a function of its path and its distinction (rule
   5). A row search breaks ties to the earlier node, so the choice is a function of the model. No
   bound depends on time, memory or the thread count; every bound counts work.
2. **A memory changes no answer.** `witness_memo`, `made` and `created_memo` each return what the
   search returned the first time. Debug builds run a sample of remembered witness answers again
   and fail on a difference (`witness_memo::checked`).
3. **Every outcome gets a scenario, or a refusal that names its cause.** A bounded search that
   ends empty says what bounded it and how much it tried. Rule 4 says exhausting the candidates
   "is a refusal that says how many were tried, never a longer search". A row search past 64
   nodes is refused with `ESS-SYNTH-003`. A row nested deeper than one level, or a beside search
   cut because the same search is already open, is named in the refusal.
4. **Which row and input witness a branch.** The row is the best-ranked accepted row of the
   first depth that has one. The input is the first candidate, in search order, that selects the
   branch on that row. Each decoy is a row on which the same input selects another branch.
5. **The suite's bytes are pinned.** `synthesis_suite_bytes_table`, the committed example trees,
   the byte pins `AGENTS.md` lists, and the `perf` lane with `--same-suites` hold them. A change
   that moves a pin names its cause beside the pin.

## Options

### A. One search per question shape, instantiated per row

Key the per-row search by the question with every literal replaced by its position. The first
row of a shape is searched as today. A later row of the same shape reuses that answer, with the
literals of the first row renamed to its own. This keeps the output only where the search treats
the literal as an opaque token, one it copies and compares for equality and nothing else.
Otherwise the question is searched exactly.

- **Output.** Unchanged by construction. No pin moves.
- **Cost on the unit, measured.** No gain. With the grounded literals abstracted, the 67
  questions of a reading form 67 shapes. With every literal of the question abstracted, the
  identity of the row beside included, they still form 67 shapes. The questions differ in their
  distinction, which is not a literal.
- **The variant that would merge them.** Leaving the distinction out of the key would merge 126
  questions into 34. That reuse is not a renaming: rule 3 builds its ladders from the moved base,
  rules 1 and 6 admit or drop a candidate by the moved value, and an ordered comparison or a
  repeat decides differently at another base. It would change inputs, and so it is an output
  change without a bound that anyone could name. It is not proposed.
- **Risk.** An opacity rule that every later ladder must respect, for no measured gain.
- **Test.** None needed. A is rejected on this measurement.

### B. A deterministic bound per related-row guard

`with_row_where` offers at most `K` rows to its goal, counted in the order the row search offers
them. After the `K`th row, the best-ranked row accepted so far wins. If no row was accepted, the
branch is refused with `ESS-SYNTH-003` naming the bound: "no row of the K the related-row search
offers selects …; the search stops at K rows". `K` joins the bounds synthesis already names: 64
candidates, 64 nodes and one level of nesting. It is chosen as the smallest value at which every
committed byte pin and example tree keeps its bytes. The plan names `K`, and each refusal says
how many rows it tried.

- **Output.** Changes wherever the bound bites. A branch whose accepted row comes after the
  `K`th row gets another row or a refusal. A branch already refused keeps its refusal, but the
  refusal now names the bound and a smaller tried count. The suite bytes of such models move.
  With `K` chosen as above, no committed pin moves, and a model that moves names this bound in
  its refusals. No format version changes, because the scenario and refusal vocabulary stays the
  same.
- **Cost on the unit.** Not measured end to end. Per reading, 93 of the 314 calls offer 17–64
  rows. A `K` of 16 removes at most 48 rows from each of them, at most 4,464 of at most 8,170
  rows offered. It also removes the candidates decided on those rows, which number 160,040 for
  the expensive creator's refused rows. Search time falls only where a removed row would have
  asked a question of its own. Memory falls with the answers and created rows that those rows no
  longer produce.
- **Risk.** It trades coverage for work, by a number. A branch witnessed today on a row after the
  `K`th loses its witness on a model that no pin holds. The refusal says so, but a model author
  cannot fix it by rewriting the model. It is the trade that rule 4 already makes for
  candidates.
- **Test.** A work test on a neutral chain model checks that the rows offered per related-row
  search stay at most `K` while the chain grows from three levels to five. Beside it, a model
  whose only accepting row is the `K + 1`th pins the refusal's text. The byte pins and
  `--same-suites` show that `K` moves no committed suite.

### C. Bounded memory, the same answers

Split each memory that lasts the whole synthesis (`witness_memo`, `made`, `created_memo`) into
two tiers. One tier is emptied when a command ends. The other keeps across commands only the
entries keyed by a creating branch's question, which are what a later command asks again.

- **Output.** Unchanged by construction (promise 2). No pin moves.
- **Cost on the unit.** No time gain, because the multiplying work happens within one command,
  and the unit alone peaks at 2.09 GB. Across commands it costs the 20–25 % of memory hits that
  come from an earlier command, unless the creator tier keeps them. That tier keeps the largest
  part: 1,678 of the unit's 1,985 created rows come from one creator. How far it lowers the peak
  of the 17-domain subset is not measured.
- **Risk.** Low for correctness, because a dropped entry is searched again with the same result.
  It adds a retention policy in three places. It leaves the unit's time unchanged and may leave
  most of the memory in the creator tier.
- **Test.** A work test synthesizes a neutral model of several commands that share a creator. It
  checks that the entries kept after the last command are at most the creator tier's count, and
  that the creator's searches run once. The `perf` inputs `chain-of-rows-on-units` and
  `caller-readings-board-48` hold the peak with `--same-suites`.

### D. A row the branch cannot select is decided before its inputs

Before searching and deciding inputs on a row, `with_row_where` evaluates whether the branch is
selected on that row with every input field unknown, using the three-valued reading the
evaluator already uses (`Truth`). Where the answer is `False`, no input can take the row. The row
is passed over without a search, exactly as `takes` would pass it over after trying every
candidate. A witness gap of the command is still reported from its plain search, so an error that
surfaced on the first row still surfaces.

- **Output.** Unchanged by construction: only rows that every candidate refuses today are
  skipped. No pin moves.
- **Cost on the unit, measured as a count.** The probe evaluated `leaves_to` with no input on
  every row the goal was offered. Per reading, 390 of the expensive creator's 860 refused rows
  are `False` without an input, so none of their 186-candidate lists needs to be built or
  decided. The other 470 are `Unknown`, because their refusal depends on the input. Every refused
  row of the other creators is `False` (28 of 28). None of the 26 accepted rows is `False`, as
  soundness requires. The time this saves is not measured. It is the decided inputs of those 390
  rows, about 72,000 of 160,040, plus the searches that only they ask.
- **Risk.** Low. The check is a sufficient condition: it never skips a row that an input could
  take. Each row costs one more evaluation. It does not bound the multiplication. A chain whose
  rows refuse through the input still pays for every row.
- **Test.** A work test on a model whose related rows mostly refuse the branch by a stored field
  alone checks that no input search runs on those rows and that the suite is byte for byte the
  one written without the check.

## Recommendation

D. It removes measured work, 390 of the dominant guard's 860 refused rows and every refused row
of the other guards, and changes no row, input, refusal or byte.

A is rejected by measurement. C bounds neither the unit's time nor the memory its creator rows
take. B is the next decision if the unit is still over budget once D is in: it is the only
option that bounds the multiplication itself, and it does so by changing output, by a named
count.

## Decision

D, implemented as follows.

- **What decides a row.** `refused_whatever_input` reads only the `when_related:` predicates that
  read no input, as the guard `selects` reads them: the row alone decides such a predicate, so it
  reads the same beside every input. A row is passed over where the branch's own predicate is
  false there, or where another branch `selects` reads holds there under no input guard and the
  branch is no refusal `answering_refusal` could take before it. A predicate reading the input is
  never decided without one: there `defined(input.<field>)` reads as false, not unknown, and the
  probe's `leaves_to` reading skipped a row an input takes (`related-guard-absent-input.yaml` lost
  a scenario).
- **A failed input search.** A row search keeps a failed input search only as its cause where no
  row is found. Where nothing is found and the input search of a row passed over fails, the
  related-row search runs again trying every row, so the cause is the one it always was. The
  search of a provided row stops at its first failure and passes no row over.
- **Measured.** On the unit (one command, `--jobs 2`, 6 GiB cap), 4,996 rows are passed over in
  its three readings and no search runs again. Time goes from 70–82 s to 70–75 s, and the peak
  from 2.10–2.15 GB to 2.03 GB: the work left is in the rows whose refusal depends on the input.
  The suite and refusals are byte for byte the same. On `a-chain-of-rows-on-units.yaml`, the
  related rows and inputs decided go from 13,192 to 10,132, the bound
  `stored_rows_decided_once_work.rs` holds.
- **Next.** B stays the next decision for the unit.

## Not in this design

- The creator side, `hinted_anew`, which takes 18 % of profile samples. It is a creator's input
  steered toward a row, and the same row bound would apply to the rows it is steered toward.
- A solver. Rule 4 and §11 keep the witness search a bounded strategy.
- A time or memory budget. Promise 1 rules out any bound that depends on the machine.
