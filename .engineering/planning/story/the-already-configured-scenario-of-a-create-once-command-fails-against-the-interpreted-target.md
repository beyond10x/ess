---
format: aep.planning-md/3
id: story:the-already-configured-scenario-of-a-create-once-command-fails-against-the-interpreted-target
kind: story
status: draft
title: The already-configured scenario of a create-once command fails against the interpreted target
summary: One synthesized scenario fails in each of two subsets of one model on 0.99.2, 0.99.14 and the 0.99.15 build; no reproduction yet, diagnosis first (downstream run reports, 2026-11-28)
tags:
- defect
- external-request
- issues-2026-11-28
relations:
- serves: vision:O2
- informed_by: story:synthesis-withdraws-a-scenario-whose-input-guard-holds-only-for-a-minted-identity-instead-of-expecting-a-refused-outcome
revision: 1
---
## Need

The synthesized scenario `<Command>/outcome/already-configured` of a create-once command fails against the interpreted target. By its name the command configures once, and its `already-configured` outcome refuses a second configuration; the scenario has not been read. A downstream control-plane specification (2026-11-28) has it as the only failing scenario left in each of two subsets of one model after hotfix 0.99.15 removes the others: 1 failed of 496 in one subset and 1 failed of 618 in the other.

The failure is not new and is not one of the causes fixed so far. It fails, once per subset, on 0.99.2, 0.99.14 and the 0.99.15 build (branch `hotfix/0.99.15`, head `4ae5283079`); the scheduling subset also failed it on 0.99.5 and 0.99.7. The run reports carry no failure message beyond `failed`.

No reproduction yet. There is no neutral model, and the failing step and expectation of the scenario have not been read: only the scenario id and its status are known. This draft is for a diagnosis before a fix.

## Outcome

The cause is found: which step of the scenario fails against the interpreted target, and whether synthesis writes a scenario the model refuses (a defect of synthesis, like the setup refusals of `story:a-synthesized-scenario-whose-setup-its-own-model-refuses-is-written-with-the-rows-its-guards-relate-or-refused-by-synthesis`), the interpreter answers wrongly, or the model is incomplete in a way synthesis should refuse by name. Then a fix, or a refusal that names the cause, with a red test first.

## Acceptance

1. A neutral model of a create-once command under `.engineering/repro/<this story>/`: `ess verify conform synthesize` writes `<Command>/outcome/already-configured`, and `ess verify conform run --target interpreted` reports it failed, on 0.99.9 or later. If no neutral model fails, this story says what was varied, and what the downstream's run shows that the model lacks.
2. The failing step and the expectation it fails on are quoted from the run's own output.
3. Red first, in the crate the cause names, then the fix; the model's other scenarios keep their bytes.
4. Every new test runs in 60 s or less.

## Fit review

1. **Need.** One synthesized scenario fails in two subsets of one model on the releases named above; a failing synthesized scenario is a defect by the standing rule of this plan.
2. **Class.** *Defect*, cause unknown.
3. **Already expressible?** Not applicable.
4. **Fit.** Siblings: `story:synthesis-withdraws-a-scenario-whose-input-guard-holds-only-for-a-minted-identity-instead-of-expecting-a-refused-outcome` (a guard that holds only for a minted identity), `story:a-synthesized-scenario-whose-setup-its-own-model-refuses-is-written-with-the-rows-its-guards-relate-or-refused-by-synthesis`, and the stories of a singleton or create-once row. The name `already-configured` suggests a refusal of a second creation; whether the row exists in the scenario's setup is the first thing to read.
5. **Second adopter.** None known.
6. **Cost.** A diagnosis, then whatever the cause needs.
7. **Considered.** (a) Diagnose first (recommended). (b) Ask the downstream for the failing step and its model. Cost: a round trip with a downstream that already gave its run reports.

## Decisions

Accept, as a defect for diagnosis.

- **AC-D1, the order.** A: diagnose from the downstream's own model with a released `ess` before asking anything of it (recommended). B: ask for a reduction first. Cost: B waits on a reply.
- Recommended: A. Not architecture; taken on default if unanswered.

## Scope

- inferred: `crates/verify/ess-conformance/src/synthesize/` and `crates/verify/ess-conformance/src/interpret/` (the cause is not known; the scenario is a refusal of a creating command)
- tests: where the diagnosis finds the cause

## Source

A downstream control-plane specification, run reports of 2026-11-28 on 0.99.2, 0.99.14 and the 0.99.15 build.
