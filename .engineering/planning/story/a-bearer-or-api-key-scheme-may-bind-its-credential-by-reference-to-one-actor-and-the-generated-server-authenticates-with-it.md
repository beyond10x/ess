---
format: aep.planning-md/3
id: story:a-bearer-or-api-key-scheme-may-bind-its-credential-by-reference-to-one-actor-and-the-generated-server-authenticates-with-it
kind: story
status: draft
title: A bearer or API-key scheme may bind its credential, named by the variable that holds it, to one actor, and the generated server authenticates with it
summary: An ess-http/1 scheme states only its kind, so the generated executable cannot tell which actor a bearer token belongs to and answers every guarded route unauthenticated; two bearer schemes validate but carry no actor (adopter request, 2026-11-30, items 1 and 2)
tags:
- external-request
- issues-2026-11-30
relations:
- serves: vision:O2
- informed_by: story:an-http-binding-declares-how-a-caller-authenticates
- informed_by: architecture-decision-record:a-binding-authenticates-the-caller-through-a-port
- informed_by: story:served-store-and-entry
revision: 1
---
## Need

A generated HTTP server cannot tell which actor called it through a bearer token. An `ess-http/1`
scheme states only its `kind` (`bearer`, `basic`, `api_key`, `mutual_tls`); who the caller is
belongs to the realization's `authenticate` function
(`architecture-decision-record:a-binding-authenticates-the-caller-through-a-port`, option B). The
entry point that `ess generate synthesize` writes has no such function: it authenticates nobody
(`--callers none`) or reads `Authorization: Actor <name>` as a demonstration
(`--callers actor-header`), and says "production authentication remain[s] a port"
(`crates/generate/ess-synth/src/rust/entry.rs:28`, `:61`; Go `go/entry.rs:174`, `:198`). A route
that requires a `bearer` scheme checks for exactly one `Authorization: Bearer <token68>` header
before its grant (`crates/generate/ess-synth/src/rust/http/bound.rs:1219-1234`, `:2610-2645`), so
in the generated executable every such route answers `unauthenticated`. A service with two machine
callers (an operator and a controller, each with its own long-lived token and its own grants) has
no way to say which token is which actor.

Reproduced on ess 0.99.22 (2026-11-30). Model: the `shelf` fixture of
`crates/edge/ess-cli/tests/fixtures/ui-http/` with a second actor `shelf.items.Auditor` that `may`
run `AddStamp`. Two bearer schemes validate, and carry no actor:

```yaml
authentication:
  schemes:
    clerk: {kind: bearer}
    auditor: {kind: bearer}
routes:
  - {command: shelf.items.AddItem, method: post, path: /items, authentication: [clerk]}
  - {command: shelf.items.AddStamp, method: post, path: /stamps, authentication: [clerk, auditor]}
```

```console
$ ess specify http validate --path spec --binding two-bearers.yaml
two-bearers.yaml — 2 route(s), 0 open, valid
```

Naming the credential's secret and the actor is refused:

```console
$ ess specify http validate --path spec --binding bearer-secret-actor.yaml
error: reading bearer-secret-actor.yaml as HTTP binding YAML: authentication.schemes.operator: unknown field `secret`, expected one of `kind`, `in`, `name`, `realm` at line 5 column 30
```

The requester's proposed syntax (theirs): optional keys on a bearer scheme naming the secret that
holds its credential and the actor it authenticates as; two schemes of one kind each bound to an
actor.

## Fit review

1. **Need.** Item 1 (a scheme names, by reference, the secret holding its credential and the actor
   it authenticates as) and item 2 (two schemes of one kind bound to two actors, so the server
   knows which actor called) are one need: the credential-to-actor mapping for static credentials
   is a fact of the surface that only hand-written code can state today.
2. **Class.** Gap. The binding has no key for it (refusal above; `SchemeSpec`,
   `crates/specify/ess-http/src/lib.rs:2199-2213`), and the generated executable cannot serve a
   guarded route at all (Need).
3. **Already expressible?** Only outside the specification: a hand-written shell around the
   generated library passes its own `authenticate` to `serve_with_static`
   (`crates/generate/ess-synth/src/rust/http.rs:795-804`). That moves the mapping, which decides
   every grant check, out of the specification into code nothing checks, so it is no answer
   (`docs/design/generic-language-features.md` § Policy, policy 1).
4. **Fit.** Not a cell of grid R or O (`docs/design/language-grids.md`): a binding key, where the
   accepted ADR puts authentication. Reuses the scheme object (optional keys beside `kind`, as
   `in`, `name` and `realm` are), the actor names of the model, and the reference-not-value rule of
   the deployment documents ("Secret entries name a Kubernetes Secret and key; the secret value
   never appears in any ESS document", `website/docs/guides/deliver/deploy-an-environment.md:53`).
   General across siblings: admitted on `bearer` and `api_key` (both a static token), refused by
   name on `basic` and `mutual_tls`. Every target: Rust and Go servers authenticate with it; the
   OpenAPI projection is unchanged (an actor binding is not a client contract); TypeScript, web and
   the interpreter serve no HTTP; refinement compares the new keys (`ESS-HTTP-012`). It answers the
   design page's open question 11 in part: the format names where the realization holds the
   credential and never reads it (`docs/design/http-presentation-binding.md:1259-1260`).
5. **Second adopter.** An internal administration API called by a deployment pipeline and by an
   on-call operator, each with its own token and its own `may:` list.
6. **Cost.** No `ess/N` change; `ess-http/1` and `ess-http-ir/1` gain two optional keys on a scheme,
   absent when not declared, so every binding without them keeps its bytes. No new code:
   `ESS-HTTP-037` widens. The generated entry point gains a `--callers` value. No migration.
7. **Alternatives.** (C) Change nothing: every adopter of the generated executable writes the same
   unchecked shell. (A) The actor names its credential in `ess/N`: refused by the ADR (transport
   facts in the model). (B1) The binding names a Kubernetes Secret and key: couples a transport
   binding to one deployment platform the environment document already owns. (B2, chosen) The
   binding names the environment variable the process reads the credential from; the runtime's
   secret slot (`ess-runtime`, `secrets: [{name, environment, key}]`) is what fills that variable
   on Kubernetes, and a developer's shell fills it locally. The requester's `secret` key is
   renamed `credential`, the word the design page uses for what a caller presents.

## Decisions

**Accept, redesigned.** Need accepted; the secret is named as the variable the server reads, never
as a platform object and never as a value.

- BC-D1, the shape:

  ```yaml
  authentication:
    schemes:
      operator: {kind: bearer, actor: example.ops.Operator, credential: {environment: OPERATOR_TOKEN}}
      controller: {kind: bearer, actor: example.ops.Controller, credential: {environment: CONTROLLER_TOKEN}}
  ```

  `actor` and `credential` come together or not at all. `credential` takes `environment: <NAME>`
  only; `file:` is named as not yet admitted until a need names it.
- BC-D2, who selects it: a binding that binds a credential gives its entry point the `--callers`
  value `binding`, its default there; `none` and `actor-header` stay selectable. The authored
  binding is the choice the 2026-10-01 decision of `story:served-store-and-entry` (D-2) required
  of an operator.
- BC-D3, the credential edge (AGENTS.md § Kubernetes credential edge): the value is read from the
  process environment at start, compared in constant time, and never written to an IR, a
  generated file, `PLAN.md`, a log line, an error body or a test fixture; the generated code
  holds only the variable's name.

## Acceptance

1. Red first, `crates/specify/ess-http/tests/compile.rs`: the shape of BC-D1 validates and
   compiles, `actor` and `credential` after `kind` in `ess-http-ir/1`; today it is the parse
   refusal above. Every existing binding fixture keeps its IR and OpenAPI bytes.
2. `ESS-HTTP-037` refuses, naming the key: `actor` without `credential` or the reverse; either on
   `basic` or `mutual_tls`; an actor the specification does not declare; an environment name that
   is not `[A-Z_][A-Z0-9_]*`; one variable named by two schemes; `file:` as not yet admitted; and a
   route whose every scheme binds an actor over an operation that reads a caller attribute (a bound
   credential supplies none), naming the attribute.
3. A refinement restates each refined route's schemes with their `actor` and `credential`
   (`ESS-HTTP-012`).
4. Rust and Go entry points, on the reproduction's model with `clerk` bound to `Clerk` and
   `auditor` to `Auditor` and both schemes required on both routes: with both variables set, the clerk's token runs `AddItem` and
   `AddStamp`; the auditor's token runs `AddStamp` and gets `not_granted` on `AddItem`; another
   token, and none, get `unauthenticated` with the `Bearer` challenge. A variable unset or empty, and two variables holding one value, make the
   server refuse to start naming the variables, never a value.
5. A redaction test, verified by mutation, shows no token in the startup record, a log line, an
   error body or a generated file.
6. `docs/design/http-presentation-binding.md` § Authentication and open question 11,
   `website/docs/reference/formats.md` and the diagnostics reference state the keys. Every new test
   runs in 60 s or less.

## Schedule

After 0.99.25 (operator, 2026-11-30); first among requests of that adopter.

## Owed lines

The id is owed to the requester.

## Source

An adopter's control-plane HTTP binding, items 1 and 2 of its request of 2026-11-30.
