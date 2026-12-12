---
created: 2026-12-11T12:00:00.000Z
title: "Retire the rustInvoke channels the 96.2 cutover left with no TS caller (steambridge_helper_ensure, steambridge_redist_install, steambridge_helper_stop)"
area: steam
files:
  - src/common/types/sidecarTransport.ts, src/common/types/ipc/rustInvoke.ts (the three constants, the channel lists and the zod tuples), src/backend/sidecar/sidecarRpc.ts (the long-timeout membership notes for helper_ensure and redist_install)
  - src-tauri/src/ipc_contract.rs (generated; pnpm gen:ipc-contract), src-tauri/src/rust_dispatch.rs (the arms)
  - src-tauri/src/steambridge_dispatch.rs (rpc_steambridge_helper_ensure, rpc_steambridge_helper_stop, rpc_steambridge_redist_install), with their tests
  - src/backend/__tests__/dialogOptionForwarding.test.ts, tauriShellSource.test.ts, steamBridgeInstallPortComplete.test.ts, src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts (channel counts and pins), src/backend/__tests__/oracle/steamBridgeHelperReady.oracle.test.ts
severity: minor
platform: any
ready: code
---

## Problem

The 96.2 cutover moved the bridged Play's session into Rust (the launch op, `steambridge_launch`), and with it the last
TypeScript callers of three rustInvoke channels. Each is still registered at every IPC layer (the TS constants and channel
lists, the zod tuples, the generated contract, the shell's dispatch arms and the `rpc_*` handlers), though nothing sends it
over rustInvoke any more. The list below comes from the 96.2-17 SUMMARY (`orphaned_channels`), the 96.2-20 SUMMARY (the helper
stop) and a fresh pass over every `RUST_STEAMBRIDGE_*`, `RUST_ENGINE_*` and `RUST_STEAMLAUNCH_*` constant the 96.2 plans
touched, run at 96.2-22: a constant counts only when no non-test file outside its shim's own file calls the shim.

| Channel | Orphaned by | Crate op's fate |
| ------- | ----------- | --------------- |
| `steambridge_helper_ensure` (`RUST_STEAMBRIDGE_HELPER_ENSURE`) | 96.2-16/17: the launch op ensures the helper in process (`session/ports.rs`), and the ensure reply no longer carries the launch secret (T-96-34); `steambridgeHelperEnsure` and `parseHelperEnsureReply` are deleted and forbidden | the op stays in `gamelib-steambridge` (`helper/ops.rs`, `HELPER_ENSURE_OP`): the session's ports call it in process; only the rustInvoke route goes |
| `steambridge_redist_install` (`RUST_STEAMBRIDGE_REDIST_INSTALL`) | 96.2-17: `installBridgeSharedRedists`, `steambridgeRedistInstall` and `parseRedistInstallReply` are deleted; the launch op and the bridge install run the pass in process | the op stays (`ops.rs`, `redist/mod.rs`): the launch op dispatches it in process; only the rustInvoke route goes |
| `steambridge_helper_stop` (`RUST_STEAMBRIDGE_HELPER_STOP`) | 96.2-20: `steambridgeHelperStop` and `parseHelperStopReply` are deleted with the fired-deadline callback that was their last caller | the op stays (`helper/ops.rs`, `HELPER_STOP_OP`): the session's `Effect` stops the helper in process; only the rustInvoke route goes |

Not on the list, and why: `steambridge_bottle_settle` keeps one TS caller, the launch gate's early cancel, which is Phase 97's
(`bridgeBottleSettle.ts`); the two `engine_deadline_*` channels were deleted outright by 96.2-21. `steamlaunch_route` has no
non-test caller either, but 96.2 did not orphan it: `steamLaunchShimSchedule.test.ts` records it as never wired (`wiredIn: '95'`)
and it belongs to that row, not this one.

## Fix

Retire the three channels in 96.4 with the family's channel retirement (D-05), the way 90.2-26 retired the four steamlib
channels, and as the sibling todo `2026-12-10-retire-steam-api-pin-resolve-and-loginusers-offline-mode-channels.md` does for
two more. Do it as the 96-15 wire checklist in reverse:

1. Delete the three constants from `sidecarTransport.ts` and drop them from the steambridge channel list, the long-timeout
   list (`helper_ensure` and `redist_install` are members; `dialogOptionForwarding.test.ts` pins both lists) and the
   `rustInvoke.ts` / zod tuple lists.
2. Regenerate the contract (`pnpm gen:ipc-contract`) so the three `RustInvokeChannel` variants and their name arms leave
   `ipc_contract.rs`; delete the three arms in `rust_dispatch.rs` and the three `rpc_*` handlers in `steambridge_dispatch.rs`
   with their tests. Never run bare `cargo fmt`: it rewrites `ipc_contract.rs`.
3. Lower the channel-count pins (`rustInvokeSchemas.test.ts`, `tauriShellSource.test.ts`) by three, with a history line each.
4. Keep the crate ops (`HELPER_ENSURE_OP`, `HELPER_STOP_OP`, the redist op): the session and the launch op call them in
   process. Check `golden_launch_flow.rs` and the `shutdown*.rs` tests, which drive them through `ops::dispatch`, still pass
   untouched; they name the channels as op names, not as rustInvoke routes.
5. Add the three constants (`RUST_STEAMBRIDGE_HELPER_ENSURE`, `RUST_STEAMBRIDGE_REDIST_INSTALL`, `RUST_STEAMBRIDGE_HELPER_STOP`)
   to `steamBridgeInstallPortComplete.test.ts`'s FORBIDDEN list so no sidecar code sends them again.

## Added by 96.3-15: `engine_bottle_reap_survivors`

A fourth channel joins the list. `engine_bottle_reap_survivors` (`RUST_ENGINE_BOTTLE_REAP_SURVIVORS`) lost its last TypeScript
caller in 96.3-15: its shim `requestBottleReap` (`enginewine/bottles.ts`) was deleted with `bridgeBottleReap.ts`
(`reapBottleSurvivors`) and the bottled setup that served it (`provisionBottle.ts`). The Rust lifecycle calls the reap in process
(`bottle::reap::reap`), so only the rustInvoke route is orphaned; keep the crate op.

Retire it with the other three, by the same checklist: the constant in `sidecarTransport.ts`, the `rustInvoke.ts` channel lists
and zod tuples, the generated contract and the dispatch arm, the channel-count pins, and the `fakeBottleRust.ts` scripted answer
(`src/backend/testUtils/fakeBottleRust.ts`). Add `RUST_ENGINE_BOTTLE_REAP_SURVIVORS` to a FORBIDDEN list so no sidecar code
sends it again.

## Added by 96.3-18: `steaminstall_install`

A fifth channel joins the list. `steaminstall_install` (`RUST_STEAMINSTALL_INSTALL`) has no TypeScript sender left: its shim
`steaminstallInstall` (`session/installShims.ts`) lost its last caller, `installDepotDownload` (`installFlight.ts`), in 96.3-17,
after 96.3-13 moved the bottled install to Rust's `install_bottle`; the bridge install's depot run has been in-process Rust since
95.2-15. The 96.3-18 importer pass finds the channel named only by the wire registry (`sidecarTransport.ts`, `rustInvoke.ts` and
its zod tuple, `sidecarRpc.ts`'s allow-list and long-timeout membership) and by tests (`dialogOptionForwarding.test.ts`,
`rustInvokeSchemas.test.ts`, `installShims.test.ts`).

Retire it with the other four, by the same checklist: delete the shim and its `steamServicesShimSchedule.test.ts` row, the
constant and its list memberships, the zod tuple, the generated contract variant and the dispatch arm, lower the
channel-count pins, and add `RUST_STEAMINSTALL_INSTALL` to a FORBIDDEN list. Keep the crate op: Rust's install route runs it in
process.

## Resolution

2026-12-12: Retired in 96.4-06 with the family's channel retirement (D-964-01): `steambridge_helper_ensure`,
`steambridge_redist_install`, `steambridge_helper_stop`, `engine_bottle_reap_survivors` and `steaminstall_install` (plus
`engine_ledger_mark_running` and `engine_ledger_mark_stopped`, which the same pass found orphaned). Crate ops kept for Rust's
in-process callers; constants FORBIDDEN in `steamBridgeInstallPortComplete.test.ts`; `RUST_INVOKE_CHANNELS` 286 -> 275.
