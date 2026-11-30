---
format: aep.planning-md/3
id: story:a-specification-directory-reads-a-file-through-a-link-that-ends-inside-it-and-refuses-one-that-ends-outside
kind: story
status: draft
title: A specification directory reads a file through a link that ends inside it and refuses one that ends outside
summary: Manifest mode refuses every link, even one ending inside the directory (a mounted, atomically replaced directory of links); the walk reads a link ending outside and reads a mounted layout twice (downstream report, 2026-11-29)
tags:
- external-request
- issues-2026-11-29
relations:
- serves: vision:O2
- informed_by: story:review-authored-discovery
- informed_by: story:format-rule-for-relaxations
revision: 1
---
## Need

A downstream runtime loads a specification from a directory that a platform mounts and replaces atomically. The mount is a directory of links: each top-level name is a link into a data link, and the data link is a link to a timestamped directory that holds the files (`system.yaml -> ..data/system.yaml`, `domains -> ..data/domains`, `..data -> ..<timestamp>`, every link resolving inside the mounted directory; a Kubernetes ConfigMap or projected volume mounted whole has exactly this shape, and a release directory `current -> releases/<id>` has the same one). The runtime refuses what `ess specify validate` refuses, so the specification it can serve is the one `ess` accepts from that directory. Reported on 0.99.2; reproduced on 0.99.22 (below): `ess` accepts no spelling of such a directory.

Asked by the reporter: will `ess` accept a listed input whose link chain ends inside the specification directory, and keep refusing one that leads outside; from which version?

Answer, from the evidence below: no released version accepts it; the earliest release that refuses a listed link is 0.21.0 (`6701d88ce6`, 2026-09-07, `fix(cli): select authored inputs through an optional manifest`). It is not built or planned: no story in the store covers it.

## What main does today (origin/main 7d3c8e4f28, 0.99.22; read and run, 2026-11-29)

The model used is the repository's own `examples/billing` (one `system.yaml` and two files under `domains/`) copied into the mounted layout; every row below is `ess specify validate --path <dir>` on the 0.99.22 release binary (SHA-256 checked against its `SHA256SUMS`), no build.

| Case | Layout | 0.99.22 |
|---|---|---|
| 1 | manifest `ess-inputs.yaml` a regular file, listing `system.yaml` and the two domain files; `system.yaml` and `domains` are links through `..data` that end inside the directory | exit 1: `specification entry "domains/email.yaml" contains a symlink at <dir>/domains; list a real contained file` |
| 1d | the same, only `system.yaml` a link inside, the domain files real | exit 1: `specification entry "system.yaml" contains a symlink at <dir>/system.yaml; list a real contained file` |
| 1b | the manifest itself a link inside (`ess-inputs.yaml -> ..data/ess-inputs.yaml`, as a mounted key is) | exit 1: `ess-inputs.yaml must be a regular non-symlink file` |
| 1c | entries spelled through the data link (`..data/system.yaml`) | exit 1: `contains a symlink at <dir>/..data` |
| 2 | manifest, one listed file a link whose chain ends outside the directory | exit 1: `specification entry "domains/email.yaml" contains a symlink at <dir>/domains/email.yaml; list a real contained file`; the same message as the inside case, so containment is never reached |
| 3 | no manifest, the mounted layout, links inside | exit 1: `[duplicate_declaration] system: the system is declared in `..<timestamp>/system.yaml` as `billing` and in `system.yaml` as `billing``; the walk reads each file under the link's spelling and again under the data directory's |
| 3c | no manifest, one link inside to a file in a plain subdirectory (`system.yaml -> real/system.yaml`) | exit 1: `duplicate_declaration`, `real/system.yaml` and `system.yaml` |
| 4 | no manifest, one domain file is a link whose chain ends outside the directory | exit 0: `billing v3 — 3 file(s), valid`; the file outside is read |
| 4b | no manifest, an extra link outside to a file the model never names | exit 1: the file outside was read and refused by its own content: `domains/stray.yaml: unknown field ...` |
| 5, 5b | the same files, real, with and without the manifest (controls) | exit 0, valid |
| 6 | manifest in the payload, `--path` the data link (`<dir>/..data`) | exit 1: `selected root <dir>/..data is a symlink; select its real directory` |
| 6b, 6c, 6d | `--path` the resolved timestamp directory, with a manifest, or without; `--path` the data link, without a manifest | exit 0, valid |

So the reporter's premise holds in part. The manifest-less walk does follow links (cases 3, 4), but over a directory mounted whole it does not work either: it fails on `duplicate_declaration`. The routes that work today are the resolved real directory (6b, 6d) and, without a manifest, the data link (6c). Whether the resolved directory is still there for the whole read when the platform replaces the mount during it: not measured (I don't know).

Where each path decides (`crates/edge/ess-cli/src/input_discovery.rs`, unchanged between `main` and 0.99.22):

- Manifest present: `acquire` (`:136-188`) refuses a manifest that is not a regular non-symlink file (`:146`, `:166`); `manifest_inputs` (`:383-464`) refuses a selected root that is a link (`:386-395`), refuses a link at any component of a listed entry (`:403-420`, message `contains a symlink at`), and only then canonicalizes the file and requires it under the canonical root (`:432-436`, `escapes the selected root`). After the first check no component is a link, so the containment check cannot fail except by a race: the manifest-mode rule is "no link", and "stays inside" is stated beside it (`docs/design/review-authored-discovery.md:106-110`) and never reached. The file is then read by the spelled path, not by the canonical path that was checked (`:427-441`).
- Related sites that treat a manifest link the same way: `pin_in` (`:212-223`), `write_pin` (`:274-281`), `listed_scenarios` (`:102-110`).
- No manifest: `legacy_specification` (`:480-533`) canonicalizes the root, walks every directory under it once by canonical path (`visited`), follows file links through `is_dir`/`yaml`, reads every `.yaml` and `.yml` it finds (hidden directories included), and checks no containment. `legacy_authored` (`:535-561`) follows links the same way; `legacy_coverage` (`:563` on) refuses any link (`coverage authored root/file is a symlink`).
- The difference is by design, not an accident: `docs/design/review-authored-discovery.md:144` ("Selected symlinks allowed by suite/4 legacy mode remain supported there. Manifest mode uses the stricter rule above; tell affected users to list real contained files or retain the supported legacy invocation") and `:211` (A17: "Preserve existing link cases"); the user guide says it at `website/docs/guides/specify/layout-and-validation.md:89` and `website/docs/reference/formats.md:121`.

Store search (`symlink`, `symbolic link`, `ess-inputs`, `input discovery`, `manifest`, `ConfigMap`, `mounted`): nothing asks for a link chain to be read. Related: `story:review-authored-discovery` (implemented; owns the rule), `story:a-pin-below-the-working-directory-is-not-silently-ignored` and `story:ess-manages-its-toolchain` (pin lookup that refuses a link manifest), `story:format-rule-for-relaxations` (what a relaxed refusal needs), `story:the-a16-socket-case-binds-under-any-tmpdir` (the test that pins the refusal).

## Outcome

Open under SL-D1 and SL-D2. A specification directory whose entries are links that all end inside it is read as the directory of real files it stands for, from a manifest or without one, and the walk reads each file once. A link whose chain ends outside the directory is refused by name in both modes. The refusal names the link and where it ends. Nothing else about an accepted document changes: its identities, source text and IR bytes are the same as for the real files.

## Acceptance

Provisional until SL-D1 and SL-D2; for A and A:

1. Red first, in `ess-cli`'s input discovery tests, with a mounted layout built in a temporary directory (a payload directory, a data link to it, top-level links through the data link): on 0.99.22 each of cases 1, 1b, 1c, 1d and 3 above is refused; after the change cases 1, 1b, 1c and 1d validate, each with the identities of the listed spellings and the text of the real files.
2. A listed entry or manifest whose chain ends outside the root, and a broken or looping chain, is refused naming the entry and the end of the chain (case 2); the manifest-less walk refuses a file link that ends outside (case 4), where it reads the file today. A chain that leaves the root and returns is refused too.
3. The walk reads each file once (case 3: the mounted layout validates, with one `system.yaml`), and the identity it reads a file under does not change when the platform replaces the mount (the data and timestamp directories are not part of an identity).
4. The file read is the canonical file that was checked, not the spelled path read again afterwards; a test replaces a link between the check and the read where the harness can.
5. Pinning a release (`write_pin`) still refuses to write through a link.
6. Documents with real files keep every answer and byte; `docs/design/review-authored-discovery.md`, the layout guide and the formats reference state the rule in one place.
7. Every new test runs in 60 s or less.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need.** A specification published by atomic replacement is a directory of links that all end inside it, and `ess` can read neither its listed form nor its walked form. The reporter's two statements are reproduced above. The reporter proposed a rule, not syntax: accept a chain that ends inside the specification directory, refuse one that leads outside.
2. **Class.** Gap in manifest mode, by design when it was written (`review-authored-discovery.md:144`): no adopter then needed a link, so the strictest rule was taken, and the rule that expresses its purpose (contained) is already written in it and unreachable. Gap in the walk: it follows links with no boundary (cases 4, 4b) and reads one file twice (case 3). Not a defect of either as documented. Not convenience: the resolved real directory is the only idiom (6b, 6d), and it moves the choice of directory, and its race with the platform's replacement, into every caller.
3. **Already expressible?** Only by the caller resolving the link and passing the real directory (6b). That idiom keeps the suite's checked figures (the specification is still validated and synthesized from files). It is the answer under SL-D1 B.
4. **Fit.** This is filesystem acquisition only (`input_discovery.rs:1`): no new key, no IR, no generated output, no grid cell. Every command that reads a specification, a scenario list or a coverage root goes through `acquire`, so one change serves them all: `validate`, `compile`, `generate`, `verify` and the pin lookup. Siblings: the manifest's `scenarios` role shares `manifest_inputs` and gets the rule with it; the two legacy readers (authored, coverage) disagree today with the walk and with each other (follow, follow, refuse), which SL-D2 settles. A relaxation of a refusal: `story:format-rule-for-relaxations` says when it needs a format; this one changes no meaning of any document, and an older `ess` refuses the directory loudly, so a pin `requires: ess <release>` in the manifest names the release (a manifest that is itself a link cannot carry it for an older build, which refuses before reading it).
5. **Second adopter.** A deployment that publishes its specification by switching a `current` link between release directories; a repository whose working tree links a shared, vendored fragment directory that sits inside it.
6. **Cost.** A: the acquisition code and its tests, a page; no format, no diagnostic code unless the refusal gets one. B: a page. The walk's change (SL-D2) refuses a layout that validates today (an outside link, case 4) and stops walking directories whose name begins with a dot, so it is a behaviour change on `ess/N` documents; a release note, and a warning before the refusal.
7. **Considered.** Change nothing and document the resolved-directory idiom (SL-D1 B); the reporter's rule, extended to the manifest, its entries and the walk (A); accept any chain (C, refused: see the boundary below).

The boundary the rule keeps. A specification is the files under the directory the caller names. A link inside it is part of the directory's own layout while it ends inside; a link that ends outside makes the directory's content depend on a path the caller did not name and the directory's owner may not control. That is the case where the boundary matters: a tree checked out from an untrusted source, a volume another party writes, a pull request's files. A link planted there would make `validate`, `synthesize` or a runtime read a file elsewhere on the host, and case 4b shows what a refusal then does: it quotes the foreign file's own key names. "Resolves inside the canonical root" is the generic form of that boundary, and the one `review-authored-discovery.md:109` already writes ("require it to remain below the canonical root"); the stricter "no link" was a way to enforce it without resolving. The residual risk is the one the output-containment story states for its own preflight: a check at one time and a read at another is not race-proof, which is why acceptance 4 reads the checked canonical file.

## Decisions

Open, lettered. Recommended: SL-D1 A, SL-D2 A, SL-D3 A.

- **SL-D1, the manifest mode.**
  - A (recommended): an entry, and the manifest itself, may be a link, or lie under one, when the whole chain is resolved and ends at a regular file under the canonical root; every other link is refused naming the entry and where it ends. Costs the resolving code and the race handling of acceptance 4. Fails closed.
  - B: change nothing in `ess`; the pages say that a directory of links is passed as its resolved real directory, and the caller resolves it. Costs every caller the resolution and its race with the platform; leaves the manifest in a mounted payload unusable as a mounted key (a link).
  - C: accept any link chain. Refused: it is case 4 with a manifest.
- **SL-D2, the walk (no manifest).**
  - A (recommended): the walk applies the boundary of SL-D1 (a file link ending outside is refused by name), reads a file once by its canonical file, and does not enter a directory whose name begins with a dot (the platform's data and timestamp directories are such names; `pins_below` already skips them). Costs a behaviour change for a layout with an outside link or yaml under a dot directory; warn first, refuse from the next release that can say so.
  - B: the walk keeps following any link and reads each canonical file once. Costs nothing that validates today; keeps case 4 (a planted link is read).
  - C: unchanged; the walk stays the legacy reader and the manifest the strict one.
- **SL-D3, the selected root.**
  - A (recommended): the root the caller names may be a link (the caller chose it; it is resolved once and is the root of the containment); a link below it follows SL-D1. Today manifest mode refuses a root link (case 6) and the walk accepts it (6c).
  - B: keep refusing a root link in manifest mode.

## Scope

- cited: `crates/edge/ess-cli/src/input_discovery.rs` (`acquire`, `manifest_inputs`, `pin_in`, `write_pin`, `listed_scenarios`, `legacy_specification`, `legacy_authored`, `legacy_coverage`) and `input_discovery_accounting_tests.rs`
- cited: `docs/design/review-authored-discovery.md` (the manifest-mode rule and the legacy rule, A16 and A17), `website/docs/guides/specify/layout-and-validation.md`, `website/docs/reference/formats.md`
- inferred: `website/docs/reference/cli.md` (the pin writer's refusal)

## Source

A downstream runtime, public, reported on 0.99.2 and asked on 2026-11-29; reproduced on the 0.99.22 release binary read-only, on a neutral model in the mounted layout.

## Owed lines

The id of this story is owed to the requesting runtime, with the 0.99.22 answers: a listed input whose link chain ends inside the specification directory is refused (manifest mode), a listed one that ends outside is refused with the same message, the manifest-less walk reads a link that ends outside and fails with `duplicate_declaration` on a directory mounted whole, and the resolved real directory is accepted. Not sent from the store.
