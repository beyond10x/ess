---
format: aep.planning-md/3
id: story:a-one-time-response-s-disclosure-cells-are-written-only-for-the-follow-ups-that-can-observe-the-value
kind: story
status: draft
title: A one-time response's disclosure cells are written only for the follow-ups that can observe the value
summary: Synthesis writes a disclosure cell per marked field, actor and outcome of every command and per view, so two downstream models cannot be synthesized in 30 minutes; fix on a branch
tags:
- defect
- external-request
- issues-2026-11-28
- one-time-response
- synthesis-time
relations:
- serves: vision:O2
- informed_by: story:disclosure-scenarios-bind-the-caller
- informed_by: story:synthesis-time-on-large-specifications-after-0-97-3
revision: 4
---
## Need

Two downstreams (both on 0.99.2, reports of 2026-11-28) found that a model which marks a few outcomes `one_time_response:` cannot be synthesized in a 30-minute job:

- an infrastructure specification did not finish in 900 s. Of its scenarios, 662 were disclosure cells and 854 refusals, against 165 ordinary scenarios; two subsets took 11.2 s against 3.2 s and over 120 s against 22.1 s without the three declarations;
- a control-plane specification: one subset ran over 1,800 s, and 82 s with its three declarations removed.

Cause, as the fix branch records it (`docs/design/one-time-response-values.md` § Finite conformance contract, items 3 and 4 (lines 99-104) on `main` at `3dc2eabde1`: "exercise each declared view", "for each declared command/outcome"): the disclosure inventory of a `one_time_response` outcome writes one follow-up cell per marked field, actor and outcome of every declared command, one denied cell per command an actor is not granted, and one read cell per declared view, whether or not the command or view touches anything the origin wrote. Each cell arranges the origin and searches a witness for the follow-up; on a model with many unrelated commands most searches fail, and the failed searches cost most.

## Outcome

Synthesis writes a disclosure cell only for a follow-up that can observe the value: the origin's own command, a command a binding invokes in reaction to an event the origin emits, a command whose declaration names an entity the origin writes (its subject, a related row a guard or source reads, a selection, an `affects:` entry), and a view that projects such an entity or reads one through a reference. Every cell of such a follow-up is still written or refused by name; a follow-up that cannot observe the value gets no cell and no refusal. An origin that writes no row narrows nothing. The design page states the rule.

## Acceptance

1. Red first, in `crates/verify/ess-conformance/tests/`: a neutral model with one `one_time_response` outcome and commands and views that touch no row the origin writes gets no disclosure cell for them; the cells of the commands and views that can observe the value keep their bytes.
2. `docs/design/one-time-response-values.md` names which follow-ups can observe a value, and the guide `website/docs/guides/verify/one-time-responses.md` says it.
3. On a model whose every command touches the origin's rows the suite is byte-identical to 0.99.13's.
4. The reported subsets are measured before and after with their scenario, disclosure and refusal counts.
5. Every new test runs in 60 s or less, the step in 120 s or less.

## Fit review

1. **Need.** A suite's disclosure checks are about the commands and views that could leak the value; cells for the rest cost the run and check nothing. No syntax is asked.
2. **Class.** *Defect*: the design page said "each declared command/outcome" without saying which can observe the value, and synthesis read it literally; the cost makes a correct model unsynthesizable.
3. **Already expressible?** No: the author can only remove the `one_time_response` declarations, which removes the check.
4. **Fit.** No source key and no format change; the suite of an affected model loses cells that check nothing. The observation rule reuses what a command's declaration already names (subject, related rows, selection, `affects:`) and the event-binding edges.
5. **Second adopter.** Already two.
6. **Cost.** Suites of models with unrelated commands beside a one-time response move (cells leave); no cell of an observing follow-up moves.
7. **Considered.** (a) Change nothing: two adopters cannot synthesize. (b) Cap the cells per origin: arbitrary, and drops observing cells too. (c) The observation rule above (recommended).

## Decisions

- **OT-D1, the rule.** A: the observation rule above, written in the design page (recommended: it is what a target that keeps the plaintext can leak through). B: a cap per origin. Cost: observing follow-ups can be dropped.
- **OT-D2, a pinned suite that moves.** A: it moves when synthesized again, named in the CHANGELOG with the rule (recommended: the cells that leave checked nothing). B: a switch that keeps the old inventory. Cost: a flag for cells that check nothing.
- Recommended: A, A. Not architecture; taken on default if unanswered.

## Status

A fix is being built on the branch `fix/one-time-response-disclosure-fan-out`, head `0f37e7206c` (2026-11-28 13:12 CET, based on `hotfix/0.99.13`), and is not released. Its measurements on the first downstream's model (one thread unless named, 0.99.13 against the change): a 5-domain subset 160.2 s, 1,097 scenarios (939 disclosure), 1,059 refusals, to 10.9 s, 500 scenarios (342 disclosure), 331 refusals; an 8-domain subset 482.8 s to 20.5 s; the whole model with 4 jobs not finished in 900 s to 176.6 s, 1,124 scenarios (342 disclosure), 1,407 refusals. On the 5-domain subset the 597 scenarios that left are all disclosure cells of commands and views that touch no row the origin writes; every other scenario keeps its bytes.

## Scope

- cited: `docs/design/one-time-response-values.md`, `website/docs/guides/verify/one-time-responses.md`
- inferred: the disclosure inventory in `crates/verify/ess-conformance/src/` (synthesis of one-time responses), `crates/verify/ess-conformance/tests/`
- inferred: `CHANGELOG.md`

## Delivery

0.99.14 is tagged (2026-11-28 14:34 CET): tag 0.99.14 on `809bd95abc` (branch `hotfix/0.99.14`), carrying the fix commit `0f37e7206c`: synthesis of a model with `one_time_response` writes disclosure scenarios only for the follow-ups that can observe the value. The rule is the design section "Which follow-ups can observe a value" in `docs/design/one-time-response-values.md`. The tag's release preparation run, https://github.com/beyond10x/ess/actions/runs/46150526169, was in progress at 2026-11-28 16:34 CET and release 0.99.14 did not exist yet. Not released when this was written.

0.99.14 is released (2026-11-28 16:59 CET): the release is public at https://github.com/beyond10x/ess/releases/tag/0.99.14 with five assets, authored by the organization bot; its release run was 46150526169.

0.99.18 is in release (2026-11-29): prepared as pull request 857 (`release/0.99.18`, preparation commit `660e0a0661`, gate 6/6 on 2026-11-29 04:26 CET); the tag does not exist yet and the release is not published when this was written (2026-11-29 06:30 CET). Its CHANGELOG names a second fix of this story's family: follow-up cells of a one-time response keep the two caller readings they fall back to across cells, where each cell searched and arranged every row again, so a model with one caller-reading command beside a one-time response, past half an hour, now takes minutes; the suite is unchanged.

0.99.18 is released (2026-11-29 08:23 CET): public at https://github.com/beyond10x/ess/releases/tag/0.99.18 with four archives and `SHA256SUMS`, authored by the organization bot. Pull request 857 was merged as `ed2a5f51c4` and the tag was pushed on that commit. The line above that says the release is in preparation states what was true before this one.
