---
format: aep.planning-md/3
id: story:a-generated-server-answers-a-readiness-and-a-liveness-route-the-runtime-model-can-probe
kind: story
status: draft
title: A generated server answers a readiness and a liveness route that the runtime model can probe
summary: The generated Rust and Go servers answer only API routes, /openapi.json and /docs, so an HTTP probe has to name a view; two fixed probe routes outside the projected contract, and the guides name them (adopter request, 2026-11-30)
tags:
- external-request
- issues-2026-11-30
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-generated-code
- informed_by: story:served-store-and-entry
- informed_by: story:a-generated-server-with-unmet-obligations-names-the-routes-that-would-serve-and-may-start-answering-each-unmet-route-unfinished
revision: 1
---
## Need

A generated Rust or Go server answers only its declared API routes, `GET /openapi.json` and
`GET /docs` (the route table of `generated/rust/gatepass/crates/gatepass-server/src/pass_service.rs`,
and the same table in Go). A path outside the table is `404`, or a static file under `--static`.
A deployer who runs the generated server, or a realization's own entry that calls the generated
`serve_with_static`, has no route whose only meaning is "the process is up" or "the system is
assembled and listening". So an HTTP readiness or liveness probe has to name an API route, which
runs a view and reads storage, or `/docs`.

The runtime model already lets a container name the probes: `readiness_path`, `liveness_path`
(`ess-runtime/1`), and `readiness_tcp_port`, `liveness_tcp_port` (`ess-runtime/2`,
`docs/design/runtime-workload-kinds.md`). The delivery guide's example names
`readiness_path: /ready` and `liveness_path: /live`
(`website/docs/guides/deliver/build-and-chart.md`), which no generated server answers. Today the
only probe that works without a hand-written route is a TCP probe of the HTTP port, and no page
says so.

The requester's proposal (theirs): the generated server answers readiness and liveness routes, or
the documentation names the path a deployer probes.

## Fit review

1. **Need.** Run a generated server under an orchestrator with HTTP probes that test the server
   itself and no view of the model.
2. **Class.** Gap in the generated entry and its documentation. No source-language cell.
3. **Already expressible?** Partly. A TCP probe of the HTTP port works. A declared view can stand in
   for a probe, but it reads storage, and it does not exist in a model without a cheap view.
4. **Fit.**
   - *Never guess*: a probe route answers a fact about the process (bound and assembled), never an
     outcome the specification decides. It fits only outside the projected API, because it is not a
     command or a view of the model.
   - The paths must not shadow a declared route. A binding that declares the same path is refused
     by name, never silently overridden.
   - Every target that has an entry point: Rust and Go, in the same generated route table, so a
     realization's own entry that calls `serve_with_static` / `Serve<C>WithStatic` answers them too.
     The interpreter has no entry point.
   - It closes the gap with the runtime model's own example (`/ready`, `/live`).
5. **Second adopter.** Any team deploying a generated server on a Kubernetes chart that
   `ess generate` lowers, whose readiness probe today would point at a view.
6. **Cost.** No format and no key. Two fixed routes in the generated route tables. The
   `surface.serving` startup record and its route count move, so the committed `generated/rust`
   and `generated/go` trees and the dual-target demonstration's compared records are regenerated
   once, with this cause beside the pins.
7. **Alternatives.**
   - Documentation only: name the TCP probe. That is cheap, but an HTTP probe still has no route.
   - A probe path chosen by flag: a second way to spell what the runtime model already names.
   - Chosen: two fixed routes, plus the documentation of both probes.

## Decisions

- RL-D1, the paths. **A (recommended): `GET /ready` and `GET /live`**, the names the runtime-model
  guide already uses. B: `/readyz` and `/livez`. C: one `/healthz` for both.
- RL-D2, a declared route on either path. **A (recommended): synthesis refuses the model, naming the
  binding and the path.** B: the declared route wins and the probe moves to a reserved prefix.
- RL-D3, the contract. **A (recommended): not in the projected OpenAPI.** The routes are named in the
  `surface.serving` record, in Go's `TARGET.md` and in the synthesize guide. B: declared in the OpenAPI document, so every
  projection's bytes move.
- RL-D4, what "ready" means. **A (recommended): ready once the system is assembled and the listener
  is bound.** Under the drafted `--unmet unfinished` mode the server is ready too, and the record
  lists the unmet routes. B: not ready while any route is unmet.

## Acceptance

1. Red first, in the served-entry tests on a neutral model: `GET /ready` and `GET /live` answer
   `200` with a fixed small body on the Rust and the Go generated server, and on a realization
   entry that calls the generated `serve_with_static`. Any other method answers `405`. Neither route
   reads storage or runs a behaviour.
2. The `surface.serving` startup record lists both routes. The OpenAPI document does not (RL-D3 A).
3. A model whose HTTP binding declares `/ready` or `/live` is refused by synthesis, naming the
   binding and the path (RL-D2 A).
4. `website/docs/guides/synthesize.md` names both routes, and
   `website/docs/guides/deliver/build-and-chart.md` names them as the paths the runtime model's
   `readiness_path` and `liveness_path` probe. The guide also names the `ess-runtime/2` TCP probe of
   the HTTP port as the form for a server that is not generated.
5. Every moved committed tree is regenerated and re-pinned with this cause beside it. Every new
   test runs in 60 s or less.

## Source

An adopter's request against 0.99.12 and 0.99.23 (2026-11-30), item 1 of its deployment questions.
