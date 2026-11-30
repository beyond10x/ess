---
format: aep.planning-md/3
id: story:a-generated-server-with-unmet-obligations-names-the-routes-that-would-serve-and-may-start-answering-each-unmet-route-unfinished
kind: story
status: draft
title: A generated server with unmet obligations names the routes that would serve, and behind an explicit flag starts with each unmet route answering unfinished
summary: One owed obligation keeps the whole generated server down and its refusal names no route that would serve; behind --unmet unfinished each unmet route answers 501 before any guard, never a default answer (adopter request, 2026-11-30, item 4)
tags:
- external-request
- issues-2026-11-30
relations:
- serves: vision:O2
- informed_by: story:served-store-and-entry
- depends_on: story:a-generated-required-field-of-a-type-the-target-cannot-generate-is-counted-as-a-synthesis-obligation-and-named-in-plan-md-and-the-startup-message
revision: 1
---
## Need

A generated server whose plan leaves one obligation on a served surface does not start at all. The
Rust and Go entry points refuse whenever any reached obligation is unmet (a command behaviour, a
view query, a binding's transformation, delivery or escalation;
`crates/generate/ess-synth/src/served.rs:62-84`), print `unmet startup obligations:` with one line
each, and exit 1 (`crates/generate/ess-synth/src/rust/entry.rs:29`, `:66-73`; Go
`go/entry.rs:90`, `:135-140`). That is the decided default (`story:served-store-and-entry`,
operator decision 2026-10-01: "refuses to start, naming the obligations, unless a realization
links them"), and 0.99.24 makes the list complete and names each place
(`story:a-generated-required-field-of-a-type-the-target-cannot-generate-is-counted-as-a-synthesis-obligation-and-named-in-plan-md-and-the-startup-message`).
Neither says which routes would serve, and an adopter cannot run the routes that are complete while
one other is owed.

The served surface already has a loud answer for an owed port: the standard refusal `unfinished`,
`501`, "the realization is unfinished: a port it runs reported an unmet obligation"
(`crates/generate/ess-gen/src/http.rs:133-140`), declared on every command of the projected
contract (`crates/generate/ess-gen/src/openapi.rs:1797-1803`) and overridable by a binding's
`refusals.unfinished` (`docs/design/http-presentation-binding.md` § Standard refusals). It is not
declared on views (`openapi.rs:2061`, `bound_view_responses`).

The requester's proposal (theirs): the refusal to start names the routes that would still work;
behind an explicit flag the server starts and answers each unmet route `501`, a loud refusal per
route, never a default answer.

## Fit review

1. **Need.** Item 4: run the complete part of a generated surface while an obligation is owed,
   and know before starting which part that is.
2. **Class.** Gap: no form starts a generated server with an owed obligation, and no output names
   the routes that would serve.
3. **Already expressible?** Only by writing the owed port by hand, which is the obligation itself.
4. **Fit.** Not a source-language cell; an entry-point flag and a startup message.
   - *Never guess* ("Generate it, create an explicit obligation, or refuse synthesis",
     `docs/design/ess-structural-synthesis-obligations-realizations-design-v0.1.md:71`): the mode
     fits. A `501` is the obligation stated at the wire, not an answer the specification decides:
     no outcome, no guard result, no effect, no event, `committed: false`. It fits only if the
     route answers it before decoding its input and before any guard runs; a route that ran its
     guards and refused with a declared outcome would answer part of what the specification decides
     with a realization that cannot answer the rest.
   - It reuses `unfinished` (and its override), the `--callers` flag pattern of the entry point,
     and the 0.99.24 places.
   - Every target: the Rust and Go entry points; the interpreter has no entry point; the OpenAPI
     projection declares `501` wherever the mode can answer it.
5. **Second adopter.** A team bringing up a generated service whose read side is complete while one
   command still waits for a hand-written external call, running the read side for its UI work.
6. **Cost.** No format, no key. A flag on the generated entry points; the startup message gains the
   serving routes; the OpenAPI projection declares `501` on views (bytes of every projected view
   move once).
7. **Alternatives.** Change nothing (the whole server stays down for one owed route). A default
   answer per unmet route (a declared outcome, an empty view): a guess, refused. Start by default
   with `501` routes: refused, the operator's 2026-10-01 default stays and the mode is opt-in.
   Chosen: the requester's proposal, with the `501` answered before anything the specification
   decides.

## Decisions

**Accept as proposed**, with the order of the check fixed (question 4).

- UR-D1, the flag: `--unmet refuse|unfinished` on the Rust and Go entry points, default `refuse`
  (today's behaviour). The startup record names the mode.
- UR-D2, which routes are unmet: a route whose operation reaches an unmet obligation, directly or
  through an event it publishes to a binding whose transformation, delivery or escalation is
  unmet, so a command never commits an effect whose delivery is owed.
- UR-D3, views: the projected contract declares `501` on every view, as on every command, so the
  mode never answers a status the contract does not declare.

## Acceptance

1. Red first, `crates/generate/ess-synth/tests/served_entry.rs`: on a neutral model with one owed
   command and one generated command and view, the refusal to start lists, after the obligations,
   the routes that would serve (method, path, operation) and the unmet ones with the obligation
   places each reaches.
2. With `--unmet unfinished` the server starts; the startup record names the mode and lists the
   unmet routes; each unmet route answers `unfinished` (`501`, or the binding's
   `refusals.unfinished`) with `committed: false` on every call, before its input is decoded and
   before any guard, with no effect and no event; every other route answers as with no obligation.
   Rust and Go.
3. A command that publishes to a binding with an unmet delivery is an unmet route (UR-D2).
4. Without the flag, and with `--unmet refuse`, the behaviour and the message of 0.99.24 are
   unchanged except for the added list.
5. The OpenAPI projection declares `501` on views (UR-D3); every moved projection tree is
   regenerated and re-pinned with this cause beside it.
6. `website/docs/guides/synthesize.md` and the entry point's `--help` state the flag.
   Every new test runs in 60 s or less.

## Schedule

After 0.99.25 (operator, 2026-11-30); first among requests of that adopter. Not a defect of
0.99.24's startup work: refusing to start is the decided default, and 0.99.24 counts and names the
obligations, which this story reads.

## Owed lines

The id is owed to the requester.

## Source

An adopter's control-plane HTTP binding, item 4 of its request of 2026-11-30.
