---
format: aep.planning-md/3
id: story:a-system-declares-an-indicator-a-named-quantity-with-a-unit-a-direction-in-which-it-is-better-and-the-view-field-it-is-read-from
kind: story
status: draft
title: 'A system declares an indicator: a named quantity with a unit, a direction in which it is better and the view field it is read from'
summary: ESS has no KPI construct (the word is only in the UI schema's metric widget); a requester asks for a declared measured quantity a later optimisation or simulation reads from the model; a generic system-level declaration carried in the IR, no metrics pipeline
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:field-sensitivity-class
- informed_by: story:feature-request-441
- informed_by: epic:generic-aggregates
revision: 1
---
## Need

Asked by a requester on another project (2026-11-29): does ESS have a construct to declare a measured quantity of a system, a KPI, with a name, a unit, a direction (lower or higher is better) and where its value is read from, so that a later optimisation or a simulation can read it from the model? The requester's model holds only an interface. Its KPIs live in prose and in a generated data file, where a tool cannot read them as the model's.

Restated as a domain fact the model cannot carry: a system has quantities that matter to the people who run it (a latency, a cost per call, an abandonment share), each with a unit, a direction in which it is better, and a place its value is read from. Today the model can compute such a number (an aggregate view) and display it (the UI's `metric` widget), but it cannot say that the number is a quantity of the system, which way is better, or hand it to a tool as a named, typed thing.

The requester's proposed spelling, labelled as theirs: a KPI with a name, a unit, a direction and a source.

## What ESS has today (origin/main 7d3c8e4f28, read 2026-11-29)

Answer to the requester: no, ESS has no KPI construct.

- `kpi` is not a domain type, a key of a specification or a word of a design page. It appears only in the UI: `schemas/ui/ess-ui.schema.yaml` (the `metric` widget's `doc`, line 800: "For KPI tiles and per-row live numbers"; the `record` doc, line 637: "KPI panels"; a page named `kpis` in the example grid, line 465), the partner-portal example's `ui.yaml` (a nav synonym and a section named `kpis`), tests that name that section, and `website/product.json` (a list of four numbers of the site's landing page). None of them declares a quantity of a system; the UI schema's `metric` is a display of one number from a view or a channel field, with a `format` (`number`, `duration`, `percent`, `bytes`), a `unit` for a duration, a `window` and a stale mark (`schemas/ui/ess-ui.schema.yaml:795-812`).
- A quantity can be computed in the model: an aggregate view's measures (`count`, `count_distinct`, `sum`, `min`, `max`, `avg`, each with `where:`), `docs/design/aggregate-views.md` and `docs/design/conditional-aggregate-measures.md`. Derived values over aggregates (ratios) are the consumer's (`docs/design/read-api-view-idioms.md`, "Derived values over aggregates are the consumer's"; `story:feature-request-441`, implemented, whose second-adopter line is "any KPI read, such as conversion rate (orders / visits) or a margin").
- A unit is a newtype (`docs/design/read-api-view-idioms.example/units.yaml`: `Millis`, `Seconds`, "a value of one unit is not assignable to a field of another").
- A declared vocabulary that the compiled IR and the documentation export carry is a pattern: `story:field-sensitivity-class` (a `sensitivity:` block of a system, carried in the IR and in `--kind docs-ir`).
- Design pages that name an objective or a metric speak of something else: a change proposal's objective (`docs/design/ess-semantic-diff-impact-evolution-design-v0.1.md`, section 35: "Product/business value remains an external objective unless modeled explicitly"), synthesis coverage (`docs/design/ess-structural-synthesis-obligations-realizations-design-v0.1.md`, section 37), and infrastructure capacity facts "without becoming a metrics system" (`docs/design/semantic-infrastructure-discovery-specification-conformance-multicloud-design-v0.1.md`, 4.16).

Store search (`kpi`, `metric`, `measure`, `objective`, `indicator`, `quantity`, `unit`): no story, epic or decision declares a measured quantity. Nearest: `epic:generic-aggregates` (computes), `story:field-sensitivity-class` (the carrying pattern), `story:feature-request-441` (a derived KPI read, answered with an idiom).

## What it is, in ESS's terms

Class: gap. A real domain fact (this number is a quantity of the system, better lower or higher, read from here) cannot be expressed, and the idiom in use (prose, a data file beside the model) moves it out of the specification, which the fit review does not accept as an answer (`docs/design/generic-language-features.md`, Policy 1).

Generic form: an **indicator** of a system: a declared, named quantity.

- Where it sits: a system-level declaration (a block of the system beside `sensitivity:`), optionally scoped to a component, naming what it measures. Whether it also sits on an aggregate or on a view field as an annotation is IN-D2.
- Its parts: a name; a type that is a numeric type or a unit newtype (the unit is the newtype's name, `Millis`, `Cents`, a count); a direction, `lower` or `higher`; and where its value is read from: a field of a view of the model (`reads: {view, field}`, checked to exist and to be numeric, with the view's parameters bound where it has them), or, for a quantity measured outside the model, an opaque source name (`external: <name>`), which validate carries and does not read (IN-D3).
- What a tool reads: the compiled IR and the documentation export carry each indicator, so an optimiser or a simulator reads the model, not a prose file. `ess verify diff` classifies an added indicator as non-breaking and a removed one, or a changed direction or type, as breaking for a reader of it (I don't know the diff's current classes; the first step reads them).

What it is not:

- No runtime metrics pipeline: ESS does not collect, sample, store or alert on a value; nothing here is a monitoring system (the infrastructure design says the same of capacity facts, 4.16).
- No target or threshold in this story: a target is a second construct with its own decision (IN-D4).
- No computation: the quantity is an existing view field; ratios stay the consumer's (`read-api-view-idioms.md`).
- Not the UI's `metric` widget: that stays a display; a later step may let it name an indicator, and does not change here.

Neighbours (grid R and O of `docs/design/language-grids.md`): a view field is read where a view is read, so an indicator's `reads:` is the cell "view field" of grid R, and refuses what grid R refuses there; the type check is grid O's. Siblings: component-level scope (steps and levels of a component), aggregate measures (the numbers it reads), the UI `metric` (displays it), conformance (a view's field is checked by its scenarios already; an indicator adds nothing to witness beyond the resolution of its `reads:`), synthesis (an indicator reads no command; nothing to arrange), every target (generated code ignores an indicator by name: a declaration with no behaviour, stated in the generation docs).

## Outcome

Open under IN-D1 to IN-D4. A system declares indicators with a name, a type or unit, a direction and a source; validate refuses an undeclared source, a non-numeric type and a missing direction by code and repair; the compiled IR and the documentation export carry them.

## Decisions

- IN-D1: the key and where it sits. Recommended: A, a system-level `indicators:` block (name chosen so as not to clash with aggregate `measures` and the UI `metric`). B, a flag on a view field (`indicator: {direction: lower}`), which cannot name a quantity measured outside the model and has no scope. Default A.
- IN-D2: component scope. Recommended: A, an optional `component:` on an indicator, validated against the declared components. B, none now.
- IN-D3: an external source. Recommended: A, `external: <name>` admitted, validated for its spelling only, so a model that holds only an interface can declare the quantity its implementation measures. B, view fields only (the requester's own model could not use it).
- IN-D4: targets. Recommended: A, not in this story; a target (a number a quantity is held to) is its own draft when an adopter asks.
- Format: one new key needs a source format version, counted with the open decision of the next version (`docs/design/generic-language-features.md`, Policy 2); which one is open I don't know, the first step reads the catalogue.

## Acceptance

Provisional until IN-D1 to IN-D3; for A, A, A:

1. A model with one indicator reading a view field validates; the IR and `--kind docs-ir` carry its name, type, direction and source; a model without the block keeps its bytes.
2. Refused by code with a repair: a `reads:` naming no view or no field; a field that is not numeric or a unit newtype of one; a missing or other direction; two indicators of one name; a component not declared.
3. An external source is carried by name and read by nothing.
4. `ess verify diff` classifies the added, removed and changed indicator, each by a test.
5. Generated code and synthesis ignore indicators by name, stated in the generation docs and checked by a test that the generated bytes of a model do not change by adding one.
6. The schema, `formats.md` and `spec-versions.md` are updated; every new test runs in 60 s or less.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** Above, apart from the requester's spelling.
2. **Class.** Gap.
3. **Already expressible.** No: computing is (aggregate views), declaring is not; prose and a data file are the idiom the policy refuses.
4. **Fit.** Reuses vocabulary (view and field names, newtype units, a block carried in the IR as `sensitivity:` is); composes with views and components; the other targets ignore it by name.
5. **Second adopter.** A service whose specification declares its own latency percentile of a read view, lower better, for a capacity tool; an order system's conversion share, higher better, for a dashboard generator.
6. **Cost.** One key, one format version counted with the next decision, four diagnostics, three diff classes, no generated-code change.
7. **Considered.** Change nothing (the quantity stays in prose). A UI-only construct (an indicator is not a display). Annotating view fields only (cannot cover a quantity measured outside the model). Chosen: a declared block of the system. The requester's proposal is taken with the key name and the source form open.

## Owed lines

Owed to the requester: the id of this story, the answer that ESS has no KPI construct today, and the four decisions. Not sent from the store.
