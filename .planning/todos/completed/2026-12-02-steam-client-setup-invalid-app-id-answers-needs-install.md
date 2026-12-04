---
created: 2026-12-02T05:41:00.000Z
title: "Steam client setup: an invalid appId answers status needs-install, so a caller that branches on status opens the install flow for a bad id"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs (ClientSetup::ensure_steam_client_ready, the numeric guard)
  - src/backend/storeManagers/steam/clientSetup.ts (ensureSteamClientReady: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

A non-numeric appId answers `{status: 'needs-install', ready: false, error: 'Invalid appId: "..."'}`. The `error` is
the only thing that tells it apart from a real missing client. A caller that branches on `status` and ignores `error`
would raise the guided-install consent for a bad id. Nothing is emitted for it, so the renderer's own
`steamClientSetupRequired` listener is not fooled; the exposure is a native channel (90-15) or the install shim
(90-16) that reads `status` alone.

Recorded by the 90-06 oracle (`client_setup--non-numeric-appid`) and copied as recorded by 90-09 (D-18).

## If it ever matters

Add a distinct status (`invalid-app-id`) once every consumer is native, and change the golden in a separate,
recorded step. Until then the two callers must check `error` first.

## Resolution (quick 261204-vzf, 2026-12-04)

Closed 2026-12-04 by quick 261204-vzf: `a4b31cab9` (the golden delta, committed alone and RED), `739b1c06b` (the Rust
producer and the native handler test), `5bc3fdeac` (the native `steamClientSetupRecheck` contract and the waiting
dialog) and `e27dccce2` (`readClientReady` and the status readers' tests).

**Decision (D-01).** A non-numeric appId (one that fails the `^\d+$` guard) now answers its own status,
`invalid-app-id`. `ready` stays false and the error text stays exactly `Invalid appId: "<id>"`, which the install
paths show as the install error. The guard still runs first, emits nothing and probes nothing (T-21-05), and the
`log::warn!` line is unchanged.

**Golden (D-02).** The TypeScript oracle retired its runs in 90-17, so `client_setup--non-numeric-appid` cannot be
re-recorded and its file is not edited (byte-identical to `9a5a31b07`). It is the third kind of documented delta in
`client_setup/deltas.json`, after the twins (261203-7fy) and the error percent (261203-qas). The replay derives the
expectation from the recording by one rule, `invalid_app_id_has_its_own_status`: within an `ensureSteamClientReady`
step, a recorded result whose status is `needs-install` and whose error begins `Invalid appId: ` takes status
`invalid-app-id`. The deltas test checks that the three kinds are disjoint and cover deltas.json exactly, and that the
rule, applied to every case, changes only this case, and in it each of the five steps' status and nothing else. The
RED commit failed on exactly those five steps.

**Precondition (D-03), checked at `9a5a31b07`.** `clientSetup.ts` went in 90-17, so the Rust `ClientSetup` is the only
producer. A grep over `src/` (outside `__tests__`) for the three entry names found these readers and no others:

- `gameInstall.ts` (the steam:// hand-off) and `gameInstallDepot.ts` (the native depot download), through
  `steamsvcShims.steamsvcEnsureClientReady` and `readClientReady`;
- `InstallGameModal.ts` `steamClientSetupCause`, which `consoleSteamTarget.ts` reuses for Console Mode;
- the `SteamClientSetup.tsx` poll.

**What each reader does now.**

- `readClientReady` passes `invalid-app-id` through instead of folding it into `needs-install`. It keeps `error` only
  when it is a string.
- Both install paths defer only for `needs-install` or `needs-launch` with no `error`. `invalid-app-id` therefore ends
  an install as an error: the reply's text, or `Steam client not ready for appId <id>` when there is none. It is never
  `deferredToSetup`. No code change; `games.test.ts` pins both paths with and without the text.
- `steamClientSetupCause` answers undefined for it, so the desktop degrade dialog and the Console Mode library-missing
  card open as for any other non-setup verdict. No code change; pinned by `InstallGameModal.test.ts` U5/U5b and
  `consoleSteamTarget.test.ts` A12.
- The waiting dialog sets its live copy only for `needs-install` and `needs-launch`. On `invalid-app-id` it keeps the
  last copy and the armed poll, installs nothing and closes nothing, as for a rejected recheck. This path is defensive:
  the dialog opens only from a `steamClientSetupRequired` push, which Rust sends only after the guard. Pinned by L6.
- `nativeChannels.json`, the regenerated `ipcSchemaSnapshot.json` and `native.ts` name the four statuses.
  `ipc_contract.rs` holds no returns text and did not change.

**Residual (D-04).** `readClientReady`'s own fallback for a transport failure, a malformed reply or an unknown status
word still answers `needs-install` with an `error`. Both of its callers check `error` before `status`, and the module
is deleted with them in Phase 90.1, so no todo is filed.

**Tests.** `gamelib-steamsvc`: 173 passed before and after (two tests changed in place, none added);
`golden client_setup: compared 23 floor 23`. RED: 2 passed, 1 failed, with five `client_setup--non-numeric-appid`
problem lines. The gamelib-shell handler test passed before and after. Clippy 1.99.1: no gamelib-steamsvc warning;
scoped rustfmt is clean. Jest: the waiting dialog 14 to 15; `clientReadyReply.test.ts` 7 (new; cases 1 and 2 were RED
first); `InstallGameModal.test.ts` 54 to 55; `consoleSteamTarget.test.ts` 98 to 99; the oracle 3; `games.test.ts`
filtered 7 to 10. `pnpm codecheck` and `pnpm check:ipc-contract` exit 0.
