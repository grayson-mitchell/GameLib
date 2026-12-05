---
phase: quick-261204-bjt
plan: 01
status: complete
subsystem: i18n / notifications / dialogs
tags: [i18n, escaping, notifications, steam, launch, rust]
requires: [quick-261204-7je]
provides:
  - plain-text interpolation census pin (src/backend/__tests__/plainTextInterpolationCensus.test.ts)
  - real-i18next pin of showEngineDialog bodies (engineDialogPlainText.test.ts)
affects: [steam sidecar notices, steampoll notifications, wine-change question]
tech-stack:
  added: []
  patterns: ["per-call interpolation: { escapeValue: false } on plain-text/value text; t_unescaped in Rust"]
key-files:
  created:
    - src/backend/storeManagers/steam/__tests__/engineDialogPlainText.test.ts
    - src/backend/__tests__/plainTextInterpolationCensus.test.ts
    - .planning/todos/completed/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md
    - .planning/todos/pending/2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md
    - .planning/todos/pending/2026-12-04-rfd-gtk-message-text-is-a-printf-format.md
  modified:
    - src/backend/storeManagers/steam/gameEngineDialogs.ts
    - src/backend/storeManagers/steam/gameLaunch.ts
    - src/backend/storeManagers/steam/gameInstall.ts
    - src/backend/storeManagers/steam/gameLaunchOverlay.ts
    - src/backend/storeManagers/steam/updateLaunchPrompt.ts
    - src/backend/storeManagers/steam/updateBridge.ts
    - src-tauri/src/steampoll_dispatch.rs
    - src-tauri/crates/gamelib-steampoll-cli/src/replay.rs
    - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
    - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
    - .planning/todos/pending/2026-12-04-linux-notification-body-may-be-parsed-as-markup.md
  deleted:
    - .planning/todos/pending/2026-12-04-escaped-interpolation-remaining-plain-text-sites.md
decisions:
  - "Value texts (InstallResult errors, log lines) render unescaped; an ERROR frame that re-interpolates one escapes it exactly once itself"
  - "The census pin classifies 14 files plus the whole steam directory; gog/setup.ts is left out because batch neighbour 261204-bjw edits it"
metrics:
  duration: ~19 min
  completed: 2026-12-04
actuals:
  tokens: 14300
  tasks: 3
  commits: 4
plan_head_before: d824a0ace79ba32f7b7782b9300a80e84ef2ac77
plan_head_after: ab527bf0c011afaf180acc81786abc7629cd6b89
---

# Quick 261204-bjt: Escaped interpolation, the remaining plain-text sites Summary

Every Steam engine, launch, overlay and update notice the TS sidecar sends (25 i18next calls), the Steam poll
notifications and the wine-change native question now place values as written, so `Baldur's Gate 3 / Director's Cut`
no longer shows as `Baldur&#39;s Gate 3 &#x2F; ...`. A source pin classifies all 40 options-carrying translate calls in
14 files, plus every file under `storeManagers/steam/`, so the split cannot drift unnoticed.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 (tracer) | `e17388f30` | gameEngineDialogs.ts: 5 calls unescaped, plus the real-i18next pin `engineDialogPlainText.test.ts` |
| 2 | `41d642b30` | gameLaunch (10), gameInstall (1), gameLaunchOverlay (1), updateLaunchPrompt (5), updateBridge (3), plus `plainTextInterpolationCensus.test.ts` |
| 3 (code) | `4c74ff121` | `render_notify_text`, replay CLI `render`, `continue_with_found_wine` use `t_unescaped`, plus 2 Rust tests |
| 3 (docs) | `ab527bf0c` | todo closed with Resolution; Linux markup todo updated; frozen_parity and rfd todos filed |

## RED / GREEN record

- **Task 1.** Baseline: five-suite jest set 5 suites / 95 passed; `pnpm -s codecheck` exit 0. RED: 4 failed, each body
  holding `Baldur&#39;s Gate 3 &#x2F; Director&#39;s Cut`. GREEN: 4 passed. Tracer gate: the verify block re-run was
  green (2 suites / 7 tests with 7je's MESSAGE pins; 95/95; grep 5; prettier, eslint 0 errors / 5 warnings, unchanged;
  codecheck 0).
- **Task 2.** RED: 5 failed, 39 passed (44): exactly the plain `it` of gameLaunch, gameInstall, gameLaunchOverlay,
  updateLaunchPrompt and updateBridge. GREEN: 44 passed. Step C: adding the option to `box.error.moving` failed exactly
  1 test (that file's escaped `it`); restored with `git show HEAD:...`, and `git diff --quiet` printed `restored`.
- **Task 3.** Baseline: replay comparison `29 replayed, 0 differ`. `frozen_parity` red as expected
  (`replay install-bottle-handoff-1026-incomplete failed`, `left: Some(2)`). RED: utils_pieces 11 passed / 1 failed
  (message held `Wine-GE&#39;s 8.0 &#x2F; x64` and `AT&amp;T &lt;beta&gt;`); steampoll_dispatch 12 passed / 1 failed
  (`&#39;`, `&#x2F;`). GREEN: steampoll_dispatch 13 passed, utils_pieces 12 passed (`every_golden_check_wine_case_replays`
  ok), replay `29 replayed, 0 differ`.

## Verification (final)

- jest, 8 suites: `Test Suites: 8 passed, 8 total`, `Tests: 116 skipped, 801 passed, 917 total`, as the plan expected.
- `node meta/steamLineCeiling.cjs`: `PASS (214 files scanned, 0 allowlisted over 1000)`.
- prettier `--check` over the eight TS paths: clean. eslint: both new tests at 0 (`--max-warnings 0`); gameEngineDialogs
  0 errors / 5 warnings; the five Task 2 sources 0 errors / 33 warnings (unchanged).
- `pnpm -s codecheck` exit 0; `pnpm -s i18n-churn-guard` clean.
- rustfmt `--check` over the four `.rs` files: exit 0. Prettier has no Rust parser, so no prettier check on them.
- clippy (`cargo +1.99.1`, three crates, all targets): 22 warnings, all in untouched shell files (login_window/*,
  single_instance.rs, main.rs, wake_lock.rs, store_embed/state.rs, shell_state.rs, native_gamepad_shape.rs); 0 in a
  touched file. Same as the baseline.
- No escaping call left on these paths: `catalog.t(` 0 / 0, `i18n.t(` 0.
- `git diff --stat HEAD` over both golden trees: empty.
- Todo gate: `OK: 54 pending todo(s)` (53 at planning, +2 new, -1 closed). `python meta/runPlanningGates.py`:
  `12/12 planning gates passed.`
- Red at baseline and still red, not fixed here: `cargo test -p gamelib-steampoll-cli --test frozen_parity` on this
  Windows machine (`env_clear` leaves the CLI no TEMP). Filed as a todo.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in the plan's test spec] Wine-change question buttons are `YES`/`NO`, not `Yes`/`No`**
- **Found during:** Task 3 GREEN.
- **Issue:** `<behavior>` said the buttons are `["Yes", "No"]`. The en catalogue has `box.yes` = `YES` and `box.no` = `NO`,
  and the check_wine goldens (`dialogs.json`) record `"YES", "NO"`. The new test failed on that one assert after the
  switch; its RED run had already failed earlier, on the message assert, as planned.
- **Fix:** the test asserts `["YES", "NO"]`, with a comment naming the catalogue and goldens. No source change.
- **Files modified:** `src-tauri/crates/gamelib-launch/tests/utils_pieces.rs`. **Commit:** `4c74ff121`.

**2. [Rule 3 - Blocking] strict-index type errors in the new tests**
- `engineDialogPlainText.test.ts` (`mock.calls[0]` possibly undefined) and `plainTextInterpolationCensus.test.ts`
  (`text[at]` is `string | undefined`) failed `codecheck`. Fixed with `?.` and `charAt`. They were caught before
  each task's commit. The census fix came after its RED run and changes no behaviour.

### Notes

- The census comments sit on a line of their own above each statement (none inside a call), each at most 120 characters.
- The replay CLI comment is above `fn render`, not inside the match arm, because rustfmt re-indents a comment there.
- `git` records the todo move as an add plus a delete, not a rename, because the Resolution changed the file a lot.
  The pending copy is gone and the completed copy carries the original frontmatter and body.

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or file access. Raw values now reach MESSAGE frames (T-261204-bjt-01, pinned by 7je's
`messageFramePlainText.test.tsx`, re-run green) and Linux notification bodies (T-03, recorded in the Linux todo's
update). rfd's GTK format string (T-04) was there before this change and is filed as a todo.

## Self-Check: PASSED

- Files: both new tests, the completed todo, both new pending todos: FOUND. The pending copy of the closed todo: absent.
- Commits `e17388f30`, `41d642b30`, `4c74ff121`, `ab527bf0c`: FOUND in `git log`.
- The user's `boot_bounds.rs` and `steamLoginPollLifecycle.test.tsx` edits and the untracked planning files are still
  uncommitted and unchanged.
