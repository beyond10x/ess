---
format: aep.planning-md/3
id: story:ess-verify-conform-synthesize-keeps-a-cache-keyed-by-the-digest-of-its-own-inputs
kind: story
status: draft
title: ess verify conform synthesize keeps a cache keyed by the digest of its own inputs, so adopters stop writing digest scripts
summary: Every adopter writes its own digest script and forge cache key and each release discards it; the command keys a cache directory by its own digest of the model, the scenarios and the options (requester's proposal B, scheduled after the benchmark gate and the synthesis-time acceptance)
tags:
- conformance
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:synthesis-time-on-large-specifications-after-0-97-3
- informed_by: story:every-synthesis-time-and-memory-regression-is-visible-on-the-commit-that-causes-it-and-each-release-records-its-numbers
revision: 1
---
## Need

A synthesized suite of a large specification costs minutes, so every adopter caches it. Each adopter writes its own digest script and its own forge cache key, one suite at a time, and each misses a case (requester input, relayed by the operator session, 2026-11-29):

- The cache key holds the ESS version (`ess --version` is in the digest of one adopter's script and in its forge key). There were 23 releases of 0.99.x between 2026-11-25 and 2026-11-29; one adopter moved its pin three times on 2026-11-29, and each move is a full synthesis in every gate, locally and on the forge, once per suite.
- One adopter cached its `blocks/` suite on the forge and its whole-system suite on disk only; every forge run synthesized the second: 249 s for 1,122 scenarios (0.99.22, 4 threads), out of a 17 min 37 s job.
- The same error was made earlier: a test step called synthesis 46 times and ran 53 minutes (`~/beyond10x/AGENTS.md`, "Tests stay fast").

The requester's proposed shape is theirs: `ess verify conform synthesize --cache <dir>`, keyed by ESS's own digest of the model, the scenarios and the synthesis options, so adopters stop writing digest scripts and a forge caches one directory. The requester notes that it does not help when ESS's own version changes.

## Outcome

Open under the decisions. `ess verify conform synthesize` can be given a cache directory. When the digest of its inputs (the compiled model, the authored scenarios and every option that changes the suite) equals a stored entry's, it writes the stored suite and does not synthesize; otherwise it synthesizes and stores. The bytes written are the bytes a run without the cache writes.

## Decisions

Requested by the operator session on 2026-11-29: file it as a story, scheduled after `story:every-synthesis-time-and-memory-regression-is-visible-on-the-commit-that-causes-it-and-each-release-records-its-numbers` and the acceptance of `story:synthesis-time-on-large-specifications-after-0-97-3`. Not started.

- CA-D1: does the key hold ESS's own version? Recommended: A, yes. A suite is a product of the synthesizer, and a release that changes bytes must not serve the previous release's entry; the byte-pinned releases (those whose synthesis is unchanged) can declare a synthesis stamp that the key holds instead of the version (the stamp the repository already keeps for its own byte pins, `crates/verify/ess-conformance/tests/fixtures/synthesis-sources.digest`), so adopters keep their cache across releases that do not touch synthesis. B, version only (simplest, the requester's complaint stays). Default A.
- CA-D2: what is cached, the suite file only or the suite and its refusals report? Recommended: both, one entry.
- CA-D3: an entry that fails its recorded digest is discarded and re-synthesized, with one line on standard error; never trusted. Recommended as stated.

## Acceptance

Provisional until CA-D1.

1. Red first, in `ess-cli`: a run with `--cache <dir>` on `examples/billing` writes an entry; a second run reads it, does not call synthesis (a counter the test reads through a hidden flag or a work count), and writes bytes equal to a run with no cache.
2. A change to the model, to a scenario file, or to an option that changes the suite (`--jobs` excluded where it does not) selects another entry; a changed option that does not change the suite (`--jobs`) selects the same one. A test per input kind.
3. A damaged entry is rejected and re-synthesized.
4. The key's inputs are listed in one place in the documentation of the command; `ess verify conform synthesize --help` names the directory form.
5. The cache is never read or written without `--cache`; no environment variable turns it on.
6. Every new test runs in 60 s or less and the test step makes no model call.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`. A command-line feature, not a language construct.

1. **Need.** Adopters pay a full synthesis per ESS pin move and per forge run, and each writes the same key logic.
2. **Class.** Convenience that is also a hazard: every adopter's digest script is a second implementation of "what the suite depends on", and a missed input serves a stale suite.
3. **Already expressible.** Yes, by each adopter's digest script; the story moves the key into the product that knows its inputs.
4. **Fit.** The command already writes a suite deterministically (`--out`), so the cache is a keyed copy of a deterministic product; the digest of the compiled model is already computed for the suite's header (I don't know the exact field; the first step reads it).
5. **Second adopter.** Any repository that synthesizes a suite in its gate has the same need.
6. **Cost.** One flag, one directory format, no format version of a specification; the cache entry layout is internal.
7. **Considered.** Change nothing: every adopter keeps its script. Cache on the forge by the adopter only: misses the ESS-owned inputs. Chosen: the keyed directory.

This story does not make synthesis faster; the cost per scenario is `story:synthesis-time-on-large-specifications-after-0-97-3` and its benchmark.

## Owed lines

Owed to the requester: the id of this story and its place after the other two. Not sent from the store.
