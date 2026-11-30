---
format: aep.planning-md/3
id: story:a-command-reads-a-component-setting-and-the-generated-server-loads-its-settings-at-start
kind: story
status: draft
title: A command reads a component setting, the generated server loads its settings at start, and a suite names the configuration it runs under
summary: setting.<name> in a guard is ESS-COMMAND-003 and as a value ESS-COMMAND-002 on 0.99.22, generated servers never load a setting, and a suite cannot set one; builds the accepted guard-read record and widens it to values (adopter request)
tags:
- backlog
- external-request
- from-adopter-report
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-wire-and-answers
- informed_by: architecture-decision-record:a-command-guard-reads-a-component-setting
- informed_by: story:component-declares-its-settings
- informed_by: story:a-view-may-answer-values-no-row-holds
- informed_by: story:a-view-field-reads-a-setting-whose-value-differs-per-environment
- informed_by: story:outcome-decided-by-environment
- informed_by: story:a-generated-required-field-of-a-type-the-target-cannot-generate-is-counted-as-a-synthesis-obligation-and-named-in-plan-md-and-the-startup-message
revision: 1
---
## Need

A value the deployment sets and the model uses (a limit, a base address, a mode) has a typed
declaration today, a component's `settings:` entry (`story:component-declares-its-settings`,
`crates/specify/ess-domain/src/component.rs`), but nothing in a command reads it, the generated
server never loads it, and a suite cannot set it. Such a value enters as a command input, so the
caller supplies what the deployment decides, and the suite checks the caller's value rather than
the configured one.

Reproduction on the 0.99.22 release binary, with a minimal model written for this story: an
`Account` with `balance: Decimal`; a command `Open {balance: Decimal}`; a component that accepts
it and declares `settings: [{name: opening-limit, type: Decimal, required: true}]` (base validates).

| change to the base | `ess specify validate` |
|---|---|
| an outcome `when: input.balance > setting.opening_limit` refusing with `OverLimit` | `ESS-COMMAND-003` (`unobservable_fact`): "`setting.opening_limit` reads `setting`, which `Open` does not declare as input" |
| a payload field `limit: setting.opening_limit` on the emitted event | `ESS-COMMAND-002` (`type_mismatch`): "`setting.opening_limit` is not one of its values" |

`ess generate synthesize --target rust` and `--target go` on the base: no generated file names the
setting (0 files), so the generated server neither reads it at start nor refuses to start without
it. No branch under `origin/` admits a `setting.` root in a command (`ess-domain/src` searched on
`main`, `integration/0.99.25` and every `integration/`, `feat/` and `story/` branch).

Requester's proposed shape, theirs: a configuration key in the specification, for example a
dotted key in a TOML file, with a type; the generated server reads it at start from a configuration
file and refuses to start when it is missing or mistyped, naming the key; conformance sets it per
scenario.

## Acceptance

- Under the format that opens it, a command reads a non-secret setting of a component that accepts
  it through `setting.<name>` in a guard (`when:`, `when_subject:`, `when_related:`) and as a value
  (`sets:`, an event payload, a response field, a binding mapping); both rows of the table above
  validate and compile, and the IR records each read. Below that format each keeps its refusal,
  naming the format.
- The generated Rust and Go servers build one typed settings value at start from the delivery of
  D2, and refuse to start when a required setting is missing or does not parse as its type, through
  the startup refusal 0.99.24 made a named obligation, naming the setting and the key it was read
  from. A setting with a fixed `value:` needs no delivery.
- A suite states the configuration each scenario runs under (D3); synthesis writes the scenarios
  of both branches of the guard above under two configurations, and a target that ignores the
  setting fails one of them. The interpreted target and the process runner start the target with
  that configuration.
- `secret: true` stays unreadable (`conflicting_declaration`), and `ess verify diff` classes a new
  required setting read by a command as breaking for a deployment.
- A model without the read keeps its IR bytes and its suite bytes.

## Fit review

1. Need: a deployment-set value the model reads, checked against the value the deployment set.
   Minimal reproduction above; the requester's shape is labelled as theirs.
2. Class: gap. Validation refuses the read (table above); no idiom states it.
3. Expressible today: only as a command input, which moves the figure from the deployment to the
   caller; the suite then checks a value the caller chose, so it is no answer
   (`docs/design/generic-language-features.md` § Policy, policy 1). The view side has a first cut
   for a setting with a fixed `value:` only (`story:a-view-may-answer-values-no-row-holds`, active).
4. Fit: `architecture-decision-record:a-command-guard-reads-a-component-setting` (accepted
   2026-10-23) already opens `setting.<name>` in guards with one suite per configuration, and its
   amendment 1 opens it in a view field. This story builds that record's guard part and extends the
   same root to value positions, so a setting is read the same way in guards, values and views
   (grid R, column `setting`). The dotted TOML key is not adopted as authored surface: the epic
   `epic:configuration-declared-once` holds that which variable or file key carries a value is
   derived per target, never chosen in the semantic layer, and `environment_variable`
   (`component.rs`) already derives one delivery from the setting's name. The 0.99.24 startup
   obligation (`story:a-generated-required-field-of-a-type-the-target-cannot-generate-is-counted-as-a-synthesis-obligation-and-named-in-plan-md-and-the-startup-message`)
   is the seam for the refusal at start and its naming, not for the declaration: it names a value
   the implementor's context owes, while a setting is declared, so the generated server loads it
   itself and owes no obligation.
5. Second adopter: a service that answers a page size or an upload limit set per deployment, and
   a gateway that admits unauthenticated calls only in a development mode (the record's own case).
6. Cost: the format the record names (a root in guards and values); the suite's `configuration:`
   and the process target's start with it; a settings loader in generated Rust and Go; a `diff`
   class. No new diagnostic code: the refusals reuse `unobservable_fact`, `conflicting_declaration`
   and `undeclared_reference`.
7. Considered: change nothing (the input idiom, refused in 3); the record's option B, an input
   filled from configuration by a binding (the record refuses it: an input no caller can send);
   the requester's key in the specification (redesigned: the key is derived from the setting's
   name per target, D2). Chosen: the record's option A, widened to values.

Decision: accept, redesigned. Covers the requester's four findings: (1) a guard cannot read a
configured value; (2) a value position cannot read one; (3) the generated server neither loads a
setting nor refuses to start without it; (4) a suite cannot set one per scenario. Also settles the
per-configuration suites `story:a-view-field-reads-a-setting-whose-value-differs-per-environment`
waits on.

## Decisions

- D1. Where `setting.<name>` may be read in a command. A: guards and value positions under one
  root, a guard comparing a setting with any operand a guard may read (an input, a stored field, a
  literal); synthesis picks the setting's value per configuration as it picks an input's, which
  widens the record's literal-only bound (recommended, the default; the first row of the table
  needs it). B: guards and values, a guard comparing a setting with literals only, as the record is
  written. C: guards only, as the record is written; a value stays a command input.
- D2. What the generated server reads a setting from. A: the environment variable the deployment
  projection already derives (`environment_variable`) and a TOML file named at start whose top-level
  key is the setting's name, the variable winning when both are set (recommended, the default). B:
  the TOML file only. C: the environment only.
- D3. How a suite sets a configured value. A: a `configuration:` per scenario group, as the record
  states; the runner starts or restarts the target once per configuration (recommended, the
  default). B: a per-scenario step that sets settings on a running target, which a server that reads
  settings once at start cannot honour.
- D4. Format. A: the guard root and the value root land in one format, one decision under policy 2
  (recommended, the default). B: the guard root first, values in the next format.
