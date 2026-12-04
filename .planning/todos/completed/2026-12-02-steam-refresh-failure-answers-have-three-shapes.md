---
created: 2026-12-02T06:55:00.000Z
title: "Steam Refresh: a failed Refresh answers null, an exec with stderr, or a rejection depending on where it failed"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs (Run::refused, Run::fail_owned, Run::sync_failed)
  - src/backend/storeManagers/steam/library/rustRefresh.ts (failOwned, syncFailed: the TS originals)
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/refresh--owned-apps-failed.json
severity: minor
platform: any
ready: code
---

## Problem

The Rust Refresh copies the three failure shapes the TypeScript had (goldens `refresh--refused-*`,
`refresh--owned-apps-failed`, `refresh--transport-failure`, `refresh--apply-throws-sync-failed`):

- a refused logon, a deferral or an empty SteamID answers `exec: null`;
- an owned-apps failure or a transport failure answers `exec: {stdout: "", stderr: <detail>}`, where a transport
  failure's detail is `Error: <message>` (the TypeScript `String(err)`);
- an apply failure answers `Err`, which the shim rethrows.

A caller that reads only `exec` cannot tell a deferral from a refusal, and the `Error: ` prefix is a JavaScript
artefact the Rust now reproduces on purpose.

## Why it is parked

The renderer reads `steamSyncStatus`, which carries the reason in every case, not the `ExecResult`. Changing the
shapes changes the shim contract (90-18).

## If it ever matters

Answer one shape: `exec` always an object, with the reason word in `stderr`, and drop the `Error: ` prefix.

## Resolution (2026-12-05)

Fixed in quick 261205-402: `6d39fa268` (Rust, the shell dispatch and the golden replay) and `d8f9db1b0` (the
TypeScript shim).

Every Steam Refresh ending now answers one shape. `exec` is always an object. A Refresh that synced answers
`N games synced` and an empty `stderr`, as before. Any other ending answers an empty `stdout` and a `stderr` that is
the reason word, alone or as `word: detail`. The words are `deferred`, `client-not-ready`, `logon-rejected`,
`owned-apps-failed` and `sync-failed`; each is the reason of the `failed` `steamSyncStatus` frame the ending emits, or
`deferred` when it emits only `idle`. `Run::failed` takes the one reason and feeds both the frame and `stderr`. The
JavaScript `Error: ` prefix is gone: a transport failure answers `owned-apps-failed: <message>`.

Where the todo was not exact, and what was chosen:

- The apply failure (and the inputs failure) now resolves with `sync-failed: <detail>` instead of rejecting. The
  evidence: `refreshThroughRust` has one caller, `SteamLibraryManager.refresh()`. Its callers are
  `handleRefreshLibrary`, which only logged and rethrew or counted the rejection, and `init()`'s
  `runOnceWhenOnline`, whose promise is dropped, so a sync failure at boot was an unhandled rejection. The renderer's
  `refreshLibrary` catch block only logged and reset the same flags its success path resets, and the IPC answers no
  `exec`. What the user sees is the `failed`/`sync-failed` frame, which is unchanged. One behaviour changes: the Humble
  ownership recompute after a Steam refresh now also runs after a sync failure, over the library the refused apply
  left unchanged, so its result is the same. `steamsvc_refresh` now rejects only when the call did not run: bad args,
  services not installed, the async runtime, an encode failure, or (in the shim) a malformed reply.
- The shutdown stop's `stderr` changed too, from `shutting-down` to `owned-apps-failed: shutting-down`, so the rule has
  no exception. Its frame is unchanged.
- The TypeScript originals in `files:` (`rustRefresh.ts`, `failOwned`, `syncFailed`) were already deleted in 90-18. The
  TypeScript side of the contract is `session/refreshShim.ts`, which now treats `exec: null` as a malformed reply.
- No golden was re-recorded or edited, `refresh--owned-apps-failed.json` included. The 10 replayed cases whose answer
  changes are entries in `refresh/deltas.json`, and the replay derives each expectation from the recording by one rule,
  `one_shape_exec`. A guard test proves the rule changes exactly those 10 cases and that the keys of `deltas.json` are
  the union of the refused-apply and one-shape tables.

Evidence, all run on Windows 2026-12-05:

- Step 0: the `gamelib-steamsvc` crate 175 passed, 0 failed (`golden_refresh` 9); the shell's `steamsvc_dispatch` 49
  passed; clippy 0 warnings; the retired oracle 3 passed; the four shim-adjacent jest suites 31 passed, 0 failed.
- RED: the shell wire test failed on `left: Null` against `{"stdout": "", "stderr": "deferred"}` (48 passed, 1
  failed); the golden binary did not compile (`E0609: no field exec on type Result<RefreshOutcome, String>`, `E0599:
  no method named reason`); the shim's malformed-reply test failed with "Received promise resolved instead of
  rejected" (8 passed, 1 failed).
- GREEN: the crate 176 passed, 0 failed (`golden_refresh` 10); `steamsvc_dispatch` 49 passed; clippy 0 warnings
  before and after; `cargo fmt --check` and `rustfmt --check` clean; the oracle 3 passed; the four jest suites 31
  passed; `pnpm codecheck`, eslint (0 errors, the one pre-existing warning) and prettier clean.

Owed, not run: no live check. What a user sees, the `steamSyncStatus` frame, is unchanged and proven by the replay's
emit comparison over every recorded case. A live run would show only the shell log line, which now names `done` or the
reason word instead of `done`/`failed`.
