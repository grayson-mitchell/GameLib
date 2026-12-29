---
phase: quick-261229-c3k
verified: 2026-12-29T00:00:00Z
status: human_needed
score: 7/7 must-haves verified
covered_files:
  - ".planning/quick/261229-c3k-failed-downloads-fix-planning-todos-pending-2026-12-27-faile/261229-c3k-PLAN.md"
  - ".planning/quick/261229-c3k-failed-downloads-fix-planning-todos-pending-2026-12-27-faile/261229-c3k-SUMMARY.md"
  - "src-tauri/crates/gamelib-downloads/tests/failed_retry.rs"
  - "src/frontend/screens/DownloadManager/__tests__/failedRowWhileQueued.test.tsx"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/failedRow.test.tsx"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/unconfirmedRow.test.tsx"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.css"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts"
  - "src/frontend/screens/DownloadManager/index.tsx"
covered_digest: "v4:sha256:03190dc3f2cb2c06d1ac766b3ced91a1bd2f047efa00301e8618f116eda27ba9"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "Fill a disk during a GOG (language + DLC), Epic and Amazon install; free space; press Retry"
    expected: "(Failed) with Retry and Remove; Retry installs to the same folder with the same choices"
    why_human: "Real store runners and a real disk failure"
  - test: "Cancel one download per store; pause one; quit during one and restart"
    expected: "Cancel reads (Canceled) with one button; pause and quit never read (Failed)"
    why_human: "Real child processes and app shutdown ordering"
  - test: "Look at the Retry and Remove buttons in a light and a dark theme"
    expected: "Both fit the icon column; the arrow is as large as the X"
    why_human: "Visual"
---

# Quick 261229-c3k Verification

**Goal:** a failed GOG, Epic or Amazon download says "(Failed)" and offers Retry; a cancelled one still says canceled.
**Status:** human_needed (live checks only). No gaps.

## Must-haves

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Failed reads (Failed) with Retry, every store | VERIFIED | `status.ts` classifies `error` without the runner; `index.tsx` label and buttons; `failedRow.test.tsx` |
| 2 | Cancel reads (Canceled), no Retry, clears only its row | VERIFIED | `offersRetry` requires `error`; `handleClearItem` returns before the queue calls; `a_cancel_is_recorded_as_abort` |
| 3 | Pause, quit, exit leave no history row | VERIFIED | `actor.rs` `settled`; pause, quit (both variants) and exit tests pass |
| 4 | Retry sends the same choices | VERIFIED | `retryParams`; shell validator accepts `size`, `dependencies` and all choice keys; Rust and jest tests |
| 5 | Retry of a failed automatic update is accepted | VERIFIED | `unattended` removed; validator otherwise the same as for Update |
| 6 | No Retry while the same game and runner is queued; Remove only clears | VERIFIED | page `inQueue`; `failedRowWhileQueued.test.tsx` |
| 7 | No Retry for sideload, mismatched game info, or a request that no longer applies | VERIFIED | `offersRetry` and its table test; the `gog-redist` library entry is `is_installed: true`, so its update Retry is offered |

## Checks run

- `npx jest src/frontend/screens/DownloadManager`: 11 suites, 195 tests passed.
- `cargo test -p gamelib-downloads --test failed_retry`: 6 passed.
- `jestMockCeiling` and `gameInfoNarrowingCeiling`: PASS.
- App not started. Full frontend suite, tsc, eslint and clippy not re-run.

## Edge notes (not gaps)

- Offline (only when the queue runs it alone) or an Epic outage records `error`, so reads (Failed) with Retry. Intended (plan default 5).
- A retried download cancelled before it ever started records nothing (`actor.rs` `record_cancelled`), so the earlier failure stays (Failed). That row describes the earlier attempt.
- A retried `gog-redist` update loses `path` and `platformToInstall` (`src-tauri/src/downloads_dispatch.rs:480-500`), since its game info records neither. The GOG update arguments read neither, so only the row's platform text is blank. The Rust fixture has no `path`, so no test shows this.
- A failed row whose game is not in the loaded library (for example after sign-out) is not rendered; only Clear List removes it. This predates the item.
