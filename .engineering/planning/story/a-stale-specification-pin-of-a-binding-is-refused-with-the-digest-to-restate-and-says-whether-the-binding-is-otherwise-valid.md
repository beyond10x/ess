---
format: aep.planning-md/3
id: story:a-stale-specification-pin-of-a-binding-is-refused-with-the-digest-to-restate-and-says-whether-the-binding-is-otherwise-valid
kind: story
status: draft
title: A stale specification pin of a binding is refused with the digest to restate, and says whether that is the only edit owed
summary: Every specification change refuses an ess-http/1 binding (ESS-HTTP-002) even when no route moved; the pin stays the exact digest, and a lone ESS-HTTP-002 says the binding is otherwise valid and names the line to write (adopter request, 2026-11-30, item 3)
tags:
- external-request
- issues-2026-11-30
relations:
- serves: vision:O2
revision: 1
---
## Need

An `ess-http/1` binding pins its specification by `specification.source_digest`, the digest of the
compiled IR (`crates/specify/ess-compiler/src/ir.rs:3905-3915`), so every change to the
specification's meaning refuses the binding until the pin is edited, even when no route changed
(`ESS-HTTP-002`, `crates/specify/ess-http/src/lib.rs:5616-5634`). The requester asks either to pin
the route set instead, or to have the check restate the digest.

Reproduced on ess 0.99.22 (2026-11-30), the `shelf` fixture of
`crates/edge/ess-cli/tests/fixtures/ui-http/` after a change that touches no route (a second
actor), binding unchanged:

```console
$ ess specify http validate --path spec --binding stale-pin.yaml
stale-pin.yaml was refused:
error[ESS-HTTP-002]: specification.source_digest: names `sha256:de0ab21ea16322f5367eb8400638fdc0cde25784929b07d38a286f5a98cb6e5a`, and the specification is `sha256:a91f3f44045a15668fd6e8c685dc3e6de081d057cb9c28e1d2514bb090f9cc1c`
```

The check already restates the digest, and every other refusal is still reported beside it; the
same binding with a route naming no command adds:

```console
error[ESS-HTTP-004]: routes[2].command: the specification declares no command `shelf.items.NoSuch`
```

What it does not say is that a lone
`ESS-HTTP-002` means the binding is otherwise valid against the new specification, nor which line
to write. `ess-transport/1` pins and refuses the same way (`crates/specify/ess-transport/src/lib.rs:515-530`).

## Fit review

1. **Need.** Item 3: a specification change that moves no route costs a binding edit whose only
   content is a digest, and nothing tells the author that the edit is all that is owed.
2. **Class.** Convenience for the edit, and a gap in what the refusal says. The pin itself is the
   documented design (`docs/design/http-presentation-binding.md:40-49`, "pinned to the
   specification's source digest", as `ess-transport/1`).
3. **Already expressible?** Yes: the refusal names the new digest (above); copying it is the idiom.
4. **Fit.** The two options, judged by the guarantee the pin gives: the server serves the
   specification its binding was checked against, by an author who read the result.
   - *Pin the route set.* A route-set digest would have to cover everything the binding's checks
     and the served surface read: each bound operation's inputs, outcomes, errors and response
     fields (the status, body and distinguishability rules, `ESS-HTTP-022` to `-025`), every view's
     parameters, and the derived route every unbound command and view gets, so a new operation
     changes it anyway. Any check that later reads one more part of the specification would have
     to widen that digest, and one that is not widened passes a change silently: a new outcome
     answered at its derived status nobody chose, a new operation served on a derived route nobody
     reviewed. It is a second identity of the specification beside the one every sibling format
     pins. Refused.
   - *The check restates the digest.* Keeps one exact identity, keeps the edit a deliberate act
     the author reviews in a diff, and costs one line. Chosen, with the refusal saying when the
     edit is all that is owed. A command that rewrites the pin by itself is refused too: it turns
     the pin into a formality and edits an authored file ESS otherwise only reads.
5. **Second adopter.** Any team with a CI job that regenerates a server from a specification and a
   binding kept in separate reviews.
6. **Cost.** No key, no format, no code: the text of `ESS-HTTP-002` (and the transport's
   equivalent) gains a sentence when it is the binding's only refusal.
7. **Alternatives.** Change nothing (the digest is already there; the author cannot tell the edit
   is sufficient without reading the whole list). Route-set pin and a rewriting command, refused
   above.

## Decisions

**Accept, redesigned.** The pin stays the exact source digest; the requester's route-set pin is
refused for the reason in question 4. The check restates the digest, and says when that is the only
edit owed.

## Acceptance

1. Red first, `crates/specify/ess-http/tests/compile.rs`: a binding whose only refusal is
   `ESS-HTTP-002` at `specification.source_digest` reads, after the digests, "the binding is
   otherwise valid against this specification; write `source_digest: sha256:<new>`"; a binding
   with any other refusal beside it keeps today's text.
2. The same for `ess-transport/1` (`crates/specify/ess-transport/tests/compile.rs`), one test per side.
3. A mismatch of `system` or `version` never says "otherwise valid".
4. `docs/design/http-presentation-binding.md` states why the pin is the exact digest (question 4),
   and `website/docs/guides/http-routes.md` shows the restatement. Every new test runs in 60 s or
   less.

## Schedule

After 0.99.25 (operator, 2026-11-30); first among requests of that adopter.

## Owed lines

The id is owed to the requester.

## Source

An adopter's control-plane HTTP binding, item 3 of its request of 2026-11-30.
