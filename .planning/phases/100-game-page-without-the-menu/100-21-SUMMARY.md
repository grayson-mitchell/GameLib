---
phase: 100-game-page-without-the-menu
plan: 21
subsystem: ui
tags: [uat, design-record, gap-closure, gates, macos-tcc]

requires:
  - phase: 100-19
    provides: the macOS shortcut label that names the Desktop, and the Desktop-access usage description
  - phase: 100-20
    provides: switch rows that move at once and revert on failure (D-24)
provides:
  - UAT item 11 and launch recipe step 5 written for D-24 and the macOS Desktop-prompt rule
  - D-24 recorded in the sketch reference, 100-RESEARCH Pattern 3 and SwitchRow's header
  - a full gate run over the gap round's final tree
affects: [100 UAT re-run, gsd-verify-work 100]

actuals:
  tokens: 940
  tasks: 2
  commits: 1
commits: 1
plan_head_before: 9fc0641987006bbb9f6458280e5776c15bf1edb5
plan_head_after: 4ff320787e01fa119a89032e5245f03048ac3462

tech-stack:
  added: []
  patterns: []

key-files:
  created: []
  modified:
    - src/frontend/screens/Game/GamePage/components/InstallTab/SwitchRow.tsx
    - .claude/skills/sketch-findings-gamelib/references/game-page.md
    - .planning/phases/100-game-page-without-the-menu/100-RESEARCH.md
    - .planning/phases/100-game-page-without-the-menu/100-HUMAN-UAT.md

key-decisions:
  - "No Desktop-slot todo: the plan amendment retired it, because every Desktop delete now needs an ownership proof"
  - "Item 11 points to launch recipe step 5 for the one case where a prompt can appear with Desktop shortcuts off"

requirements-completed: [D-01, D-12, D-24]

coverage:
  - id: D1
    description: "UAT item 11 expects switches that move at once and states when a macOS Desktop prompt is a failure; recipe step 5 covers dev runs"
    requirement: "D-24"
    verification:
      - kind: other
        ref: "parseUatItemsWithStats over 100-HUMAN-UAT.md: 21 headings, no parse gap, item 11 result still issue"
        status: pass
    human_judgment: true
    rationale: "Whether the running app meets the expected line is the operator's re-run of item 11."
  - id: D2
    description: "The sketch reference, research Pattern 3 and SwitchRow's header state the D-24 rule"
    requirement: "D-24"
    verification:
      - kind: other
        ref: "grep for D-24 in game-page.md and 'Amended by D-24' in 100-RESEARCH.md; prettier --check on SwitchRow.tsx"
        status: pass
    human_judgment: false
  - id: D3
    description: "The repo's gates on the gap round's final tree, including the Rust shell and shortcuts tests"
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-shell -p gamelib-shortcuts"
        status: pass
      - kind: unit
        ref: "jest in three jobs (Meta 1/2, Meta 2/2, the rest); two Meta files re-run alone"
        status: pass
    human_judgment: false

duration: 20min
completed: 2026-12-27
status: complete
---

# Phase 100 Plan 21: D-24 Record and Gap-Round Gate Run Summary

**The live checklist and design record now describe switches that move at once and say when a macOS Desktop prompt is a failure; every gate is green, with two compile-heavy Meta files green only when re-run alone.**

## Performance

- **Duration:** about 20 min
- **Started:** 2026-12-27T10:34:54Z
- **Completed:** 2026-12-27T10:55:00Z
- **Tasks:** 2
- **Files modified:** 4

## Accomplishments

- UAT item 11 expects the D-24 behaviour and the macOS "Applications & Desktop shortcut" label. Its `result:` stays `issue` for the operator.
- Launch recipe step 5 explains the Desktop prompt: allowed once with Desktop shortcuts on, a failure with it off, and attributed to the terminal or IDE under `pnpm tauri:dev`.
- The sketch reference, 100-RESEARCH Pattern 3 and SwitchRow's header carry D-24. The invoke-timeout branch is described as kept for a bound added back, since no invoke has one today.

## Task Commits

1. **Task 1: D-24 and the Desktop-prompt rule** - `4ff320787e` (docs)
2. **Task 2: gate battery** - no commit; no gate needed a code fix

## Gate Results

| Gate | Result |
|------|--------|
| `cargo test -p gamelib-shell -p gamelib-shortcuts` | pass, every `test result` line ok (shell unit set 2201 passed, 2 ignored) |
| `cargo +1.99.1 clippy` + `clippyRatchet.cjs` | PASS (darwin) |
| jest, Meta shard 1/2 | 2406 passed, 13 skipped, **15 failed** in two files (see below) |
| jest, Meta shard 2/2 | 2255 passed, 16 skipped |
| jest, everything but Meta | 8863 passed, 498 suites |
| `shimAbiGate` and `msvcCallbackBaseLayout`, re-run alone | 30 of 30 passed |
| `pnpm codecheck` | pass |
| `pnpm lint` | pass, 0 errors, production PASS and tests PASS |
| `pnpm find-deadcode` | PASS |
| `pnpm gameinfo-narrowing-ceiling` | PASS |
| `pnpm jest-mock-ceiling` | PASS, 582 calls in 149 files, no new site |
| `pnpm i18n && pnpm i18n-churn-guard` | pass, clean, no catalog changed |
| Meta i18n suites | 236 passed, 1 skipped, 3 suites |
| `pnpm planning-gates` | 12 of 12 |

`pnpm test:ci` was run as three parallel jest jobs, as the dispatch directed, not as the single command. The 15 failures under that load read `zig cc ... failed (exit null)` and `spawn Unknown system error -88`. Both files passed alone on the same tree, and neither was changed by this gap round. The exact cause under load was not established.

Cargo test and clippy ran before the Task 1 commit. That commit changes no Rust file, so their results hold for the final tree.

## Threat T-100-48: closing note

100-19 once transferred a risk here: a Desktop shortcut add or remove deleting whatever sits at `~/Desktop/<title>.app`. It is closed, so no todo was filed. `mac.rs::link_desktop` and `remove.rs` delete a Desktop item only when `proof.rs` attributes it to GameLib. The tests, all in `src-tauri/crates/gamelib-shortcuts/` and all in the passing run above:

- Add: `darwin_a_real_desktop_bundle_gamelib_cannot_prove_it_wrote_is_refused_not_replaced`, `darwin_a_dangling_desktop_link_elsewhere_is_refused_not_replaced` (`tests/golden_add.rs`)
- Remove: `a_users_own_desktop_bundle_is_kept_uncounted_and_logged_as_unproven`, `a_users_own_same_named_app_survives_and_is_refused`, `a_foreign_desktop_item_beside_a_gamelib_bundle_is_kept_and_the_notice_names_only_applications` (`tests/remove.rs`)
- Proof: `a_link_to_the_bundle_is_ours_and_a_link_elsewhere_is_not`, `a_regular_file_is_never_a_desktop_link` (`src/proof.rs`)

## Operator: what to re-run

Quit any running `pnpm tauri:dev` and start it again first (recipe step 2). The gap round changed Rust code, including 100-19's, which step 2 does not name.

In `/gsd-verify-work 100`, re-run UAT items **1, 6, 8, 9, 11, 12, 20 and the new 21**.

## Decisions Made

None beyond the two in the frontmatter.

## Deviations from Plan

The plan's own amendment block replaced the Desktop-slot todo (step 5), `backend-di-ceilings` and the old cargo command. Those were followed as written there.

Small wording additions, with no code change:

- Item 11's `expected:` is longer than the plan's text: it adds that a Desktop link made earlier is still removed with the setting off, and points to step 5 for the exception.
- Step 5 adds the amendment's two facts: a user's own app at `~/Desktop/<title>.app` is read when the Install tab loads and can prompt, and the label follows the setting.
- The plan's `read_first` names `shortcuts.ts`, which no longer exists; the Rust crate was read instead.

`graphify update .` was not run: the only source change is a comment, and this worktree has no graph.

## Issues Encountered

The two load-sensitive Meta files above. Worktree setup needed `pnpm download-helper-binaries` and `pnpm exec vite build` before the shell would compile; both left the tree clean.

## Self-Check

PASSED: the five files exist, commit 4ff320787e is on the branch, and the seven named Rust tests appear as ok in the cargo log.
