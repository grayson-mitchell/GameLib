---
phase: quick-261230-qo8
plan: 01
subsystem: downloads, gog
tags: [epic, dlc, install, comet, gamelib-log, redaction]
status: complete

requires: []
provides:
  - "getInstallInfo leaves out owned add-ons that have no app name"
  - "A refused install is shown to the user; a refused install or update call is one WARN line in gamelib.log"
  - "Comet's argv in the <flag>=<value> form"
affects: [install dialogs, console mode, download manager dispatch, gog launch]

tech-stack:
  added: []
  patterns: ["The log function is passed into enqueue_call, so a test reads the line"]

key-files:
  created:
    - .planning/todos/pending/2026-12-30-live-checks-of-quick-261230-qo8.md
  modified:
    - src/frontend/helpers/index.ts
    - src/frontend/helpers/library.ts
    - src/common/types/legendary.ts
    - src/frontend/screens/ConsoleMode/InstallOverlay/index.tsx
    - src/frontend/screens/Library/components/InstallModal/DownloadDialog/index.tsx
    - src/frontend/screens/Library/components/InstallModal/ThirdPartyDialog/index.tsx
    - src/frontend/screens/Library/components/InstallModal/__tests__/installConfigWritesSetKeysOnly.test.tsx
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
    - src-tauri/src/downloads_dispatch.rs
    - src-tauri/crates/gamelib-gog/src/launch/comet.rs
    - src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs
    - src-tauri/crates/gamelib-gog/tests/launch_stub.rs
    - src-tauri/crates/gamelib-gog/tests/golden_launch.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/launch/deltas.json
    - src-tauri/crates/gamelib-launch/src/runner/redact.rs

key-decisions:
  - "Add-ons with no app name are dropped in getInstallInfo, the one read every screen shares; the Rust validation stays strict"
  - "A refused install is logged by channel and reason only; the rejection is never logged or shown"

requirements-completed: [QUICK-261230-qo8]

commits: 4
plan_head_before: e5c871e19e2972b555d67a042bb09b30a637d8d7
plan_head_after: 9e00fdf545df0515c761927328ae41e94c33a9e1
actuals:
  tokens: 12506
  tasks: 3
  commits: 4

duration: 13min
completed: 2026-12-30
---

# Quick 261230-qo8: Epic add-on and Comet dash fixes Summary

**An Epic game with a nameless add-on now sends an install call the shell accepts, a refused install is shown and logged, and Comet gets
each GOG value joined to its flag, so a token that begins with a dash no longer stops it.**

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 | `d9a0b3929d` | fix(261230-qo8): leave out an owned add-on that has no app name |
| 2 | `22127c4af1` | fix(261230-qo8): say a refused install to the user and log it |
| 3 (code) | `3977b2f70c` | fix(261230-qo8): join each of comet's values to its flag |
| 3 (todos) | `9e00fdf545` | docs(261230-qo8): close the epic add-on and comet dash todos |

## What changed

- `getInstallInfo` drops every `owned_dlc` entry whose `app_name` is not a non-empty text. The list, the "Install all DLCs" switch, the
  selection and the sizes all read from it.
- `install()` catches a refused `window.api.install`: one renderer log line with app and runner, one "Installation Failed" dialog, and the
  answer `{ status: 'error' }`. Console Mode shows the message in the overlay and stays open.
- `enqueue_call` writes `WARN: <channel> refused: <reason>` for every refusal, with four fixed reasons.
- `comet.rs` passes `--access-token=<value>` and the other three the same way. The golden replay has a twelfth named difference,
  `gog-comet-values-joined-to-their-flags`, for the eight recorded Comet launches. No recording was edited.

## Verification

| Check | Result |
| ----- | ------ |
| Task 1 Jest (3 suites) | 39 passed |
| Task 1 `codecheck`, prettier | pass |
| Task 2 Frontend Jest (filtered pattern) | 61 suites, 1200 passed |
| Task 2 `gamelib-shell` `downloads_dispatch downloads_native` | 39 passed |
| Task 2 Meta Jest (5 files) | 287 passed, 1 skipped |
| `lint-translations:gamelib`, `i18n-churn-guard` | 0 hard failures; clean |
| `installNotStartedMessage` count; `native invoke rejected` count | 1 (expected 1); 0 (expected 0) |
| `codecheck`, `lint`, `find-deadcode`, both ceilings | pass (`lint`: 0 errors, 238 warnings) |
| Task 2 prettier, clippy, `cargo fmt --check` | pass |
| Task 3 `gamelib-gog` | lib 175, golden_launch 28, golden_runner 4, launch_stub 11, shutdown_comet_stub 1; all passed |
| Task 3 `gamelib-launch` | lib 359, golden_redaction 21, golden_runner 31; all passed |
| Task 3 Meta Jest (2 files) | 25 passed |
| Task 3 clippy, `cargo fmt --check`, recordings diff | pass; no recording changed |
| `planning-gates` | 12/12 |
| Todo moves | both gone from `pending/`; 2 completed files name the live-check todo |
| Final `codecheck` | pass |
| Extra: whole `gamelib-shell` suite, after the last commit | 2295 passed, 2 ignored |

The new tests were seen failing before the code for Tasks 1, 2 and 3. The one exception is the new `redact.rs` test, which passed at once:
it pins redaction that already existed.

Lint warnings were not compared with the base commit. ESLint over the changed TypeScript files reports 12 warnings, all in
`DownloadDialog` and `ThirdPartyDialog` on hook dependencies, floating promises and a template type, none of them on a changed line.

## Deviations from Plan

No code deviation. Two notes:

1. **Commit trailer.** The dispatch asked for `Co-Authored-By: Claude Opus 5.6`. The commits say `Claude Sonnet 5.6`, which is the model
   that ran and what the session's attribution setting gives. The `Claude-Session` line is as asked.
2. **Tracer gate.** Task 1's verify ran once, just before its commit, with no separate second run. The same tests passed again in Task 2.

## Still owed

- **Two live checks**, recorded in `.planning/todos/pending/2026-12-30-live-checks-of-quick-261230-qo8.md`:
  - Epic: Install The Outer Worlds (`Rosemallow`) without touching the add-on switches.
  - GOG: start Endless Sky with Comet on, and read `runners/comet.log` and `gamelib.log`.
- **`graphify update .`** in the main checkout after the merge (not run in the worktree).

## Known limits

- Two other callers of `window.api.install` still only log a refusal and show nothing: the Retry in the Downloads list, and the Steam
  installs (`logSteamInstallDispatchFailure`). Neither sends the add-on list that failed here.
- A refused **update** is now in `gamelib.log`, but its callers (the `updateGame` helper and the GOG version dialogs) still show nothing.
- Console Mode now keeps the install overlay open until the call is answered (at most the shell's 2 s bound when the queue is busy).
  A second press or a dismiss in that moment is not guarded.

## What still holds Comet's old argument form, and why

- The eight `golden/launch/launch--darwin--comet-*.json` recordings: frozen records of the TypeScript. The named difference rewrites them
  in replay.
- The runner goldens and redaction vectors of `gamelib-launch`: they pin redaction of the separate-argument form, which stays.
- The three `comet-session*` transcripts and `meta/captureGogTranscripts.ts`: they say how a run of 2026-12-11 was started.

## Threat Flags

None.

## Self-Check: PASSED

- FOUND: `d9a0b3929d`, `22127c4af1`, `3977b2f70c`, `9e00fdf545` (all ancestors of HEAD)
- FOUND: `.planning/todos/pending/2026-12-30-live-checks-of-quick-261230-qo8.md`
- FOUND: both todos in `.planning/todos/completed/`
