---
phase: quick-270102-ff3
plan: 01
subsystem: frontend
tags: [notices, store-embed, layout]
status: complete
requires: []
provides:
  - '--notice-strip-height on the document root, left free by .WebView__embedContainer'
  - 'A store page whose open resolves during a suppression hold is hidden again'
  - 'Notices no longer hide the store page'
affects: [NoticeStack, useStoreEmbedHost, StoreEmbedSuppressionContext]
key-files:
  created:
    - src/frontend/components/UI/NoticeStack/__tests__/noticeStrip.test.tsx
  modified:
    - src/frontend/components/UI/NoticeStack/index.tsx
    - src/frontend/components/UI/NoticeStack/index.scss
    - src/frontend/screens/WebView/index.css
    - src/frontend/screens/WebView/useStoreEmbedHost.ts
    - src/frontend/components/UI/NavShell/StoreEmbedSuppressionContext.tsx
    - .planning/todos/pending/2026-12-30-in-app-notices-are-hidden-behind-store-pages.md
key-decisions:
  - 'The store page leaves a strip for the one notice stack; only overlays that block the page hide it'
  - 'The notice stack is capped at half the window height and gets overflow only while capped'
requirements: [QUICK-270102-ff3]
plan_head_before: adb29c4e32304d8b7d425f0c05d4f0af85db07c8
plan_head_after: e8354bb2a5561903a17538de8e552399c8159b2f
commits: 5
actuals:
  tokens: 14900
  tasks: 3
  commits: 5
completed: 2027-01-02
---

# Quick 270102-ff3: Keep in-app notices visible beside an open store page Summary

The notice stack now publishes the room it takes and the store page ends above it, a page that opens during a hold is hidden
again, and notices no longer hide the page. Frontend only, proven in jsdom and source gates; nothing was looked at live.

## Commits

| Task | Commit       | Message                                                                  |
| ---- | ------------ | ------------------------------------------------------------------------ |
| 1    | `3c619b6167` | feat(270102-ff3): reserve a strip for the notices under an open store page |
| 2    | `a6f6d47027` | fix(270102-ff3): hide a store page again when its open lands during a hold |
| 3    | `9eef7d3d1e` | test(270102-ff3): narrow the strip test's element lookups for codecheck  |
| 3    | `67bed2b8c1` | fix(270102-ff3): notices no longer hide the store page                   |
| 3    | `e8354bb2a5` | docs(270102-ff3): the notices todo now only owes its live checks         |

The todo cites these hashes. If the merge rewrites them, update the todo.

## Gate results

| Gate                                  | Result                                                             |
| ------------------------------------- | ------------------------------------------------------------------ |
| Jest selection of Task 3, at HEAD     | 35 suites, 744 tests passed (baseline 34 and 714)                  |
| `pnpm jest-mock-ceiling`              | PASS, 580 calls in 149 files (baseline 582)                        |
| `pnpm codecheck`                      | exit 0 (failed once on the new strip test, fixed in `9eef7d3d1e`)  |
| `pnpm lint`                           | exit 0, 0 errors, 238 warnings, production and tests ceilings PASS |
| `pnpm find-deadcode`                  | PASS, 288 baselined                                                |
| todo frontmatter gate                 | OK, 20 pending todos                                               |
| `npx prettier --check`, changed files | clean (the todo is prettier-ignored, no check claimed)             |
| sass compile of `NoticeStack`         | exit 0, both new classes present                                   |

Red before green:

- Task 1: 8 suites failed before the change (the strip test's six behaviour cases, the two strip source gates, the height cap
  gate, the updated selectors), then 81 of 81 passed.
- Task 2: properties 50, 51, 52 (both directions), 53 and 56 failed before the change. Properties 54 and 55 are guards and hold
  either way.
- Task 3: the seven per-notice import gates and the two-toast probe failed before the change. The three positive controls and
  the existing Dialog, Dropdown and tour suppression tests passed throughout.

## Deviations from Plan

1. **[Rule 1 - Bug] Type errors in `noticeStrip.test.tsx`.** Task 1's verify has no codecheck, so Task 3's found them. Fixed in a
   commit of its own, `9eef7d3d1e`.
2. **`NavShell/index.tsx` comment changed.** It said `AppNoticeStack` needs to be inside the suppression provider, which is no
   longer true. The plan allowed this for a false claim. `App.tsx` makes no false claim and is untouched.
3. **Property 55 compares hide counts before and after the open resolves**, not an absolute count. The harness's identity
   `useCallback` re-runs the suppression effect on every render, so the absolute number is a harness artefact.
4. **Ran in an isolated worktree**, with `pnpm install` there. `graphify update .` was left to the orchestrator, as instructed.

## Not done

- No live check. jsdom has no layout engine and no native view, so the tests prove the property, the class, the stylesheet and
  the order of calls, not that the page really ends above the notice. The owed checks are in the todo (`ready: live-gate`).
- `.planning/LIVE-CHECKS.md` was not edited.

## For the live checks

Read in `App.css`, not run: the controller hints bar is a grid row below `<main className="content">`. The stack is fixed to the
window's bottom, while the strip is left at the bottom of the content. With the hints showing, the gap above a notice will
probably be larger than needed, and the stack may overlap the hints bar as it did before this change.

## Known Stubs

None.

## Self-Check: PASSED

- `noticeStrip.test.tsx` and the todo exist.
- `3c619b6167`, `a6f6d47027`, `9eef7d3d1e`, `67bed2b8c1`, `e8354bb2a5` are ancestors of HEAD.
- No file deletions in `adb29c4e32..HEAD`.
