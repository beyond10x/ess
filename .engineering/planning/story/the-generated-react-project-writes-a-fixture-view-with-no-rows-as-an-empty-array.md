---
format: aep.planning-md/3
id: story:the-generated-react-project-writes-a-fixture-view-with-no-rows-as-an-empty-array
kind: story
status: draft
title: The generated React project writes a fixture view with no rows as an empty array
summary: 'A fixture view with no rows was written as rows: [ , ], which tsc refused with TS2322; fixed in 0.99.10'
tags:
- defect
- ess-ui
- issues-2026-11-28
relations:
- serves: vision:O2
revision: 1
---
## Defect

`ess generate ui --target react` wrote a fixture view with no rows as `rows: [\n      ,\n    ]` in `src/fixtures.ts`: an array of one `undefined`, which `tsc` refused with TS2322 once for each such view, so the generated project did not type-check. The rows were joined and wrapped unconditionally (`crates/ui/ess-ui-react/src/fixtures.rs:266-267` at 0.99.9: `format!("rows: [\n      {},\n    ]", rows.join(…))`).

Reported by a downstream application on 0.99.9 (2026-11-28) and reproduced the same night with a document of one collection over a view whose fixture file holds `rows: []`.

## Outcome

A fixture view with no rows is written as `rows: []`, and the generated project type-checks; a view with rows is written as before.

## Acceptance

1. A test in `crates/ui/ess-ui-react/tests/` generates a project whose fixture index answers one view with `rows: []` and asserts `rows: []` in `src/fixtures.ts`; red on 0.99.9.
2. The generated projects of every other committed fixture keep their bytes.
3. The new test runs in 60 s or less.

## Delivery

Fixed in 0.99.10: commit `b21702031c` ("an empty fixture view is written as rows: []"), tag 0.99.10 on that commit (branch `hotfix/0.99.10`). [0.99.10](https://github.com/beyond10x/ess/releases/tag/0.99.10) is released, published 2026-11-28 04:59 CET by the organization bot with four archives and `SHA256SUMS`. Pull request 848 brought it to `main` on 2026-11-28 09:36 CET (merge `f88255dcc4`). The fix changes no format key.
