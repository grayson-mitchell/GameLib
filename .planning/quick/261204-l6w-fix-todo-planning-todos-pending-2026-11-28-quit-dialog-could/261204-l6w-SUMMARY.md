---
phase: quick-261204-l6w
plan: 01
subsystem: quit-dialog
status: complete
tags: [quit-dialog, rustInvoke, gamelib-launch, i18n, tauri-shell]
requires:
  - "TrackedRegistry::games() in gamelib-launch (exists)"
  - "quick 261128-r53's unnamed quit sentences"
  - "quick 261204-djh's rfd 0.16.1 floor (Linux % in message text)"
provides:
  - "launch_games_list: a bounded registry read answering [{ runner, key }]"
  - "gamesList shim in src/backend/launchrust/runner.ts"
  - "named / several / unnamed game sentences in the quit dialog"
  - "tOrFallback(key, fallback, values?) with escapeValue false"
affects:
  - src/backend/quitHandler.ts
  - src/backend/sidecar/bootstrap.ts
tech-stack:
  added: []
  patterns:
    - "registry-read rustInvoke channel mirrored from launch_games_running (crate op, shell arm, contract, shim)"
    - "validate a shim's unknown reply in the pure handler, fall back to the safe sentence"
key-files:
  created:
    - src/backend/__tests__/i18nFallback.test.ts
    - .planning/todos/completed/2026-11-28-quit-dialog-could-name-the-running-game.md
  modified:
    - src-tauri/crates/gamelib-launch/src/lib.rs
    - src-tauri/crates/gamelib-launch/tests/stub_game.rs
    - src-tauri/src/launch_dispatch.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/launchrust/runner.ts
    - src/backend/launchrust/__tests__/runner.shims.test.ts
    - src/backend/__tests__/engineWineShimSchedule.test.ts
    - src/backend/__tests__/tauriShellSource.test.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
    - src/backend/sidecar/sidecarRpc.ts
    - src/backend/__tests__/dialogOptionForwarding.test.ts
    - src/backend/quitHandler.ts
    - src/backend/__tests__/quitHandler.test.ts
    - src/backend/i18nFallback.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/__tests__/quitTeardownWiring.test.ts
    - public/locales/en/gamelib.json
  deleted:
    - .planning/todos/pending/2026-11-28-quit-dialog-could-name-the-running-game.md
decisions:
  - "Q-01: launch_games_list is a new gamelib-launch op beside launch_games_running, [] in, [{ runner, key }] out, bounded, not a kill op, not unbounded"
  - "Q-02: the list is read only after isGameRunning resolved true; a rejected read is unnamed with no list read"
  - "Q-04: wine reads as sideload, then distinct { runner, key } pairs are counted; two runs of one game are that one game, named"
  - "Q-05: title from getGameInfo().title for the five library runners only, no app-name fallback, trimmed, never percent-escaped"
  - "Q-07: tOrFallback keeps one i18next.t call site; with no values its second argument is the bare fallback (the exact two-argument call)"
metrics:
  duration: "14 min"
  completed: 2026-12-04
  tasks: 3
  files: 23
actuals:
  tokens: 16136
  tasks: 3
  commits: 3
plan_head_before: 77b902d6c37ba41bb83fe776984f6100de1aadb4
plan_head_after: 40b9aa2db0d696b83eb7b3b9b7d2bf9fb01e548d
---

# Quick 261204-l6w: the quit dialog names the running game Summary

The quit dialog now reads `<title> is running. Quitting GameLib closes it. Quit anyway?` for one game and
`Several games are running. Quitting GameLib closes them. Quit anyway?` for two or more. It gets the names from a new
bounded `launch_games_list` rustInvoke channel, which answers only `[{ runner, key }]`. Every failed or malformed read
falls back to the unnamed sentence, and the dialog still opens.

## Commits

| Task | Commit | Description |
| ---- | ------ | ----------- |
| 1 | `3499ce144` | feat: `launch_games_list` crate op, shell arm, contract (226 to 227), regenerated `ipc_contract.rs`, `gamesList` shim and tests (14 files) |
| 2 | `cb8871f13` | feat: quitHandler named, several and unnamed forms; `tOrFallback` values path; bootstrap `runningGames`/`gameTitle`; two `gamelib.json` keys (7 files) |
| 3 | `40b9aa2db` | docs: todo moved to `completed/` with `## Resolution (quick 261204-l6w, 2026-12-04)` |

`plan_head_before` is `77b902d6c`, the HEAD after the sibling l6u and l6v commits. It is not the plan's base
`df3545311`. All three commits since then are this item's.

## Measured results

| Gate | Plan expectation | Measured |
| ---- | ---------------- | -------- |
| `cargo test -p gamelib-launch --lib` | >=230, 0 failed | 234 passed, 0 failed (includes l6v's 4 new sanitize tests) |
| `cargo test -p gamelib-launch --test stub_game` | ==19, 0 failed | 19 passed, 0 failed |
| `cargo test --bin gamelib-shell launch_dispatch` | >=66, 0 failed | 66 passed, 0 failed (the `#[cfg(unix)]` survivor test is not compiled on Windows) |
| `pnpm -s check:ipc-contract` | exit 0 | exit 0 (`ipc_contract.rs` and `ipcSchemaSnapshot.json` up to date) |
| five Task 1 jest suites | >=658, 0 failed | 659 passed, 0 failed (656 before) |
| cargo fmt + rustfmt + clippy `-p gamelib-launch -D warnings` | exit 0 | exit 0 |
| shell clippy findings in `launch_dispatch.rs`/`rust_dispatch.rs` | ==0 | 0 (18 warnings elsewhere, unchanged) |
| codecheck + eslint `--max-warnings 0` + prettier (Task 1 `.ts`) | exit 0 | exit 0 |
| quitHandler + i18nFallback + quitTeardownWiring | >=40, 0 failed | 66 passed, 0 failed (29 before) |
| RED check: those three suites against the HEAD `quitHandler.ts`, `i18nFallback.ts` and `bootstrap.ts` | fail | 16 failed, 50 passed (sources restored afterwards) |
| diPhaseGates + nativeChannelOwnership | ==131 | 131 passed |
| appShellFlows `-t "CR-04"` | ==3 | 3 passed |
| `pnpm i18n --fail-on-update` and translation.json/protocol.ts untouched | exit 0 | exit 0, exit 0 |
| `grep -c 'Quitting GameLib' gamelib.json` | ==5 | 5 |
| buttons / `cancelId: 0` / gate grep | ==3 | 3 |
| codecheck + eslint `--max-warnings 21` + prettier (Task 2 `.ts`) | exit 0 | exit 0, 21 warnings (the existing 12 + 1 + 8) |
| todo moved, Resolution heading count | ==1 | 1; `launch_games_list` occurs 4 times |
| `pnpm -s planning-gates` | 12/12 | 12/12 |

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The crate's op-count test needed 28 -> 29**
- **Found during:** Task 1 (first `--lib` run: 233 passed, 1 failed)
- **Issue:** `the_twenty_one_launch_ops_are_in_the_table` asserts `OPS.len() == 28`, and the plan did not list it.
  Adding `launch_games_list` made it 29.
- **Fix:** Changed the assertion to 29, with a ladder comment `// Quick 261204-l6w: 28 -> 29, launch_games_list.`
- **Files modified:** `src-tauri/crates/gamelib-launch/src/lib.rs`, a file already in the plan
- **Commit:** `3499ce144`

**2. [Rule 1 - Lint ceiling] `tOrFallback` keeps a single `i18next.t` call site**
- **Found during:** Task 2 eslint gate (23 warnings against the ceiling of 21)
- **Issue:** The plan's two-branch body added a second `i18next.t` member access, which raised one more
  `import-x/no-named-as-default-member` warning. The new test's `i18next.init` raised a second.
- **Fix:**
  - `i18nFallback.ts` now has one call: `(i18next.t as TranslateOnce)(key, values === undefined ? fallback : { defaultValue, replace, interpolation: { escapeValue: false } })`.
    With no values, the runtime call is still exactly `i18next.t(key, fallback)`. The cast only widens the second
    parameter to a union that no single typed overload names.
  - The test uses i18next's named `init` export. i18next 22 binds its member functions, so this is the singleton's
    `init`.
  - The warnings are back to 21.
- **Files modified:** `src/backend/i18nFallback.ts`, `src/backend/__tests__/i18nFallback.test.ts`
- **Commit:** `cb8871f13`

**3. [Process] Task 2's RED was shown after the fact**
- I wrote the Task 2 implementation and its tests in one pass, so no RED run came before GREEN.
- To show the tests bite, I put the HEAD versions of `quitHandler.ts`, `i18nFallback.ts` and `bootstrap.ts` back in
  place and ran the three suites: 16 failed. Then I restored the new sources.
- The expected red is in the named, several, values and wiring tests. The fallback-to-unnamed cases pass at HEAD by
  design, because HEAD always shows the unnamed sentence.

**4. [Process] Task 3 staged only the completed path**
- `git mv` had already staged the deletion of the pending path. Running `git add` on the now-missing pending path
  failed with a pathspec error, so only the completed path was added.
- The commit holds both the deletion and the addition. Git records them as a delete plus an add rather than a rename,
  because the Resolution grew the file past the rename-similarity threshold.

The plan was otherwise executed as written. None of the sibling commits (l6u: `20ac345d7`, `14cf91336`; l6v:
`d7749bc1f`, `324b0531d`, `77b902d6c`) is this item's, and none is a failure.

## Known Stubs

None.

## Not verified live

- The named and several dialogs were proven by unit, shell and crate tests, not on a running build.
- The Linux `%` path relies on quick 261204-djh's rfd 0.16.1 floor. It is covered by djh's pending todo
  `.planning/todos/pending/2026-12-04-rfd-gtk-percent-message-live-check-on-linux.md`, and no second todo was filed.
- The `#[cfg(unix)]` re-adopted-survivor list assertion in `launch_dispatch.rs` compiles and runs only on Unix (CI). It
  was not run on this Windows machine.

## Self-Check: PASSED

- All three commits exist in `git log`: `3499ce144`, `cb8871f13`, `40b9aa2db`.
- `src/backend/__tests__/i18nFallback.test.ts` and
  `.planning/todos/completed/2026-11-28-quit-dialog-could-name-the-running-game.md` exist.
- The pending todo path is gone.
- `git status` shows only the other sessions' paths: `boot_bounds.rs`, `steamLoginPollLifecycle.test.tsx` and the
  untracked `.planning` dirs. Those were not staged or touched.
