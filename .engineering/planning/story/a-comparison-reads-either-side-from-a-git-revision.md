---
format: aep.planning-md/3
id: story:a-comparison-reads-either-side-from-a-git-revision
kind: story
status: draft
title: A comparison reads either side from a git revision
summary: ess verify diff and impact take paths, so a gate checks the base revision out first (downstream report 2026-11-28)
tags:
- downstream-report
- issues-2026-11-28
relations:
- serves: vision:O2
- decomposes: epic:adopter-gaps-verdicts
revision: 3
---
## Outcome

`ess verify diff` and `ess verify impact` read either side of a comparison from a git revision of the
repository they run in, as well as from a path: the revision's tree is read without a checkout of it, the
`ess-inputs.yaml` or `system.yaml` found at the named directory of that tree decides the model, and the output
names the revision it resolved, so a comparison of "the specification on `main`" with "the specification in this
tree" is one command.

## Need

A downstream gate compares the specification of a pull request with the specification of its base. Today
`--from` and `--to` of `ess verify diff` and `ess verify impact` are paths (`website/docs/reference/cli.md`,
"`ess verify diff`": `--from <FROM>`, `--to <TO>`, no description), so the gate first checks the base revision
out into a second directory and passes both.

Reproduction in neutral words: a repository with a specification under `spec/`, one commit that adds a command
input; `ess verify diff --from spec --to spec` compares a tree with itself and says nothing; the comparison of
the commit with its parent needs a second tree.

Requester's proposal, labelled as theirs: `ess verify diff --from <git revision>`.

## Fit review

Per `.agents/skills/assessing-external-requests/SKILL.md`.

1. **Need, apart from the syntax.** Compare a specification at a revision with another, with no second checkout
   to create and clean up.
2. **Class.** Convenience: it can be expressed today with a second tree (`git worktree add <dir> <revision>`, or
   `git archive <revision> <dir> | tar -x -C <empty directory>`) and two paths. It is a convenience a gate runs on
   every pull request, so the choice below is about where the checkout happens, not whether the comparison is
   possible.
3. **Already expressible?** Yes, with the idiom of question 2. The idiom moves no checked figure out of the
   specification; the second tree is plumbing. The search of the store (`diff`, `revision`, `from a git`),
   `docs/design/`, `website/docs/reference/cli.md` and `CHANGELOG.md` on `main` finds no story and no release
   that reads a revision: `ess specify toolchain install` says "building from a git revision or a tag is not
   supported" and concerns installing `ess`, not reading a model.
4. **Fit.** The siblings that take two specifications as `--from` and `--to` paths are `ess verify diff` and
   `ess verify impact`; the commands that take two suite or deployment files (`ess verify conform diff`,
   `ess generate deployment diff`, `ess infra diff`) read a file, not a specification tree, and keep paths. The
   directory-input rules (`ess-inputs.yaml` selection, symlink refusal, `requires:`) apply to the revision's
   tree exactly as to a path.
5. **Second adopter.** Any repository that gates a change on `ess verify diff --fail-on breaking` against its
   base branch; any release job that compares a tag with the previous tag.
6. **Cost.** A new flag or value form on two commands, a read of the git object store, a refusal for an
   unresolved revision, and the reference page. No format version and no new diff classification. If `git` is
   read through its binary, the binary must be on `PATH`; otherwise a library dependency.
7. **Considered.** (a) Change nothing: the gate keeps its checkout step. (b) A prefixed value
   (`--from git:<revision>[:<directory>]`). (c) Separate flags (`--from-rev`, `--to-rev`). The requester's
   spelling, `--from <git revision>` itself, is not one option: a value that is both a path and a revision is
   ambiguous when a directory is named like a branch.

## Decisions

Accept, redesigned: the need is real and small; the proposal's shared spelling for a path and a revision is not
taken.

- **RV-D1, the spelling.**
  - A (recommended): `--from-rev <revision>` and `--to-rev <revision>` beside `--from` and `--to`, each pair
    mutually exclusive, with the directory in the revision named by an optional `--rev-path <directory>`
    defaulting to the repository root. Costs two flags per command; no path is ever read as a revision. Fails
    closed on a name that is both.
  - B: a prefix inside the value, `git:<revision>[:<directory>]`. Costs a reserved prefix: a directory named
    `git:x` is written `./git:x`.
  - C: change nothing. Fails closed (nothing is read).
- **RV-D2, how the tree is read.**
  - A (recommended): the `git` binary (`git archive` into a temporary directory outside every checkout, removed
    afterwards); a missing binary refuses naming it. Costs a runtime dependency on `git` that CI and hosts have.
  - B: a git library. Costs a dependency in `ess-cli` and its supply-chain review.
- **RV-D3, the commands.**
  - A (recommended): `verify diff` and `verify impact`, which share the two specification arguments.
  - B: `verify diff` only. Costs a second story the first time `impact` is asked for.
- Recommended: A, A, A. Not architecture; taken on default if unanswered.

**Requester input, 2026-11-28 21:20 CET.** The requesting downstream answered: RV-D1 = A, the recommended option (`--from-rev` and `--to-rev`). Recorded as requester input, not as a decision of the owner; the story stays a draft until the operator accepts it.

## Acceptance

Each case runs in 60 s or less and builds no cargo project.

1. Red first, in an `ess-cli` test over a temporary repository created by the test: a commit that adds a command
   input; `ess verify diff --from-rev HEAD~1 --to-rev HEAD` reports the change that `--from` and `--to` over two
   checkouts of the two commits report, byte for byte on `--format json`.
2. A revision that does not resolve exits 1 naming the revision and the repository; a revision whose tree holds
   no specification at the directory is refused as a missing input, not as an empty comparison.
3. `--from-rev` with `--from` is refused by name; a path named like a branch is read as a path.
4. The temporary tree is outside every checkout and is removed on success and on refusal.
5. `ess verify impact` takes the same flags and the same cases; the output names the resolved revision (its full
   object name).

## Scope

- cited: `crates/edge/ess-cli/src/main.rs` (`VerifyCommand::Diff`, `VerifyCommand::Impact`)
- inferred: `crates/edge/ess-cli/tests/` (a new case file beside the diff tests)
- cited: `website/docs/reference/cli.md` (`ess verify diff`, `ess verify impact`)
- inferred: `CHANGELOG.md`

## Owed lines

Owed to the requesting downstream (G4 of its report of 2026-11-28): the release line when the story ships. Not sent: that session was stopped on 2026-11-28 22:21 CET and a message restarts a stopped session. No release carries the story.
