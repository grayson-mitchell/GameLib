---
phase: quick-261229-c3k
plan: 01
subsystem: ui
tags: [downloads, retry, react, rust-tests]
requires: []
provides:
  - "A failed download of any store reads (Failed) and offers Retry; a cancelled one reads (Canceled)"
  - "offersRetry and retryParams, the one rule for when Retry is offered and what it sends"
  - "Rust tests that pin what the finished history records per store"
affects: [download-manager]
key-files:
  created:
    - src/frontend/screens/DownloadManager/__tests__/failedRowWhileQueued.test.tsx
    - src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/failedRow.test.tsx
    - src-tauri/crates/gamelib-downloads/tests/failed_retry.rs
  modified:
    - src/frontend/screens/DownloadManager/index.tsx
    - src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx
    - src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.css
    - src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts
    - src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts
    - src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/unconfirmedRow.test.tsx
key-decisions:
  - "A failed row that offers no Retry has one button, Remove from Downloads, with the same X as the Remove button beside Retry"
requirements-completed: [QUICK-261229-c3k]
actuals:
  tokens: 12300
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 27c02258c88df0ff56af9ccc56082ec90861483a
plan_head_after: 1e1aa37bab96bb27ee809e437606e6d0d8aa54ab
completed: 2026-12-29
status: complete
---

# Quick 261229-c3k: Failed downloads of every store say Failed and can be retried

A failed GOG, Epic or Amazon download now reads "(Failed)" and offers Retry, as a Steam one does. Retry is not offered while
the same game is queued or downloading, for a sideloaded entry, for an entry whose stored game info names no matching store, or
where the library shows the request no longer applies (Steam exempt). No production Rust changed and no recorded golden moved.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 | 75ba1880ad | The status of a row no longer depends on its store; Retry and Remove buttons |
| 2 | 354164af27 | `offersRetry` holds the whole table; the page passes `inQueue` |
| 3 | 1e1aa37bab | `failed_retry.rs` |

## Tests seen to fail

- Task 1: `failedRow.test.tsx` 19 of 27 failed before the fix (GOG, Epic, Amazon, and the automatic update for Steam too).
- Task 2: 40 of 195 DownloadManager tests failed before the fix. One failure was a real crash, see deviation 1. The page test
  failed for the two queued cases only.
- Task 3: each case passed on first run, as planned, then went red under a mutation of `actor.rs`, each applied alone and
  restored. `git diff --exit-code` over `src` and `tests/fixtures` is clean.

| Mutation | Red |
| -------- | --- |
| `record_run` records `error` for a cancelled run | cancel |
| `held` in `settled` always false | pause |
| quit branch of `settled` disabled | quit (the dropped wake-up variant) |
| exit branch of `settled` disabled | exit |
| `add_to_finished` drops `installLanguage` | the entry is enough to retry |
| `add` never replaces | asked for again runs once |

Each per-store test stops at its first red store (GOG), so Epic and Amazon were not seen red one by one.

## Final results

- `npx jest src/frontend`: 444 suites, 7670 tests, all passed.
- `npx tsc --noEmit`: clean. ESLint on the folder: 0 errors, 8 warnings (the limit is 10).
- `jestMockCeiling` and `gameInfoNarrowingCeiling`: PASS.
- `npx prettier --check` over the TypeScript and CSS files written: clean. This summary is under `.planning`, which prettier
  ignores.
- `cargo test -p gamelib-downloads`: 191 passed, 0 failed (`failed_retry` 6).
- `cargo clippy -D warnings`: clean for the host and for `x86_64-pc-windows-gnu`. `cargo fmt --check`: clean.
- `git diff --stat 1e4743bcb9 -- public/locales src/common/types/ipc`: nothing.

## Deviations from Plan

**1. [Rule 1 - Bug] A history entry with `{}` as its game info crashed its row**
- Found during Task 2. The row destructured `install.is_dlc` from the stored game info, so the redistributables entry with no
  library entry threw on render. This predates the plan. Fixed in `DownloadManagerItem/index.tsx` (354164af27), with a test.

**2. [Test change] The quit case needed a second variant**
- With only the quit branch of `settled` disabled, the quit case stayed green: a received quit wake-up also marks the run
  paused, so `held` records nothing. The case now also covers a dropped wake-up (full command channel), where only the quit
  flag protects the history. That variant went red.
- Two mutations beyond the plan's were run, for the other two claims (last two rows of the table).

**3. [Attribution] Commit trailer**
- The commits are signed `Claude Sonnet 5.6`, the model that ran this, not `Claude Opus 5.6` as the dispatch asked.

**4. [Side effect] A git hook ran during the first mutation round**
- Restoring `actor.rs` with `git checkout --` ran `.husky/post-checkout` (`pnpm i` and `pnpm download-helper-binaries`), which
  downloaded the gitignored helper binaries into this worktree. No tracked file changed. Later restores used a copy.

## Known Stubs

None.

## Live checks still open

None was run and the app was not started. From the plan, with `pnpm tauri:dev`:

- macOS: a GOG install with a language and a DLC that fills the small disk shows "(Failed)" with the repeat arrow and the X;
  Retry after freeing space installs with the same choices, and the failed row has the X only while it runs.
- macOS: the same with an Epic and an Amazon game.
- macOS: a cancel reads "(Canceled)" with one X, once per store; a pause and a quit never read "(Failed)".
- macOS: both buttons in a light and a dark theme, the arrow as large as the X.
- Windows: the first two steps once with a GOG game that needs redistributables.
- Linux: the first two steps once with a native Linux GOG game.

Only a test covers the failed automatic update.
