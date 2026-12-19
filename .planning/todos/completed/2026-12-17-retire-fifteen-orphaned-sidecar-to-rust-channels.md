---
created: 2026-12-17
title: "Retire the 15 sidecar-to-Rust channels 92.3-20 left with no TS caller (92.3 WR-07)"
area: ipc
severity: medium
platform: any
ready: code
source: "92.3-REVIEW.md WR-07, deferred by 92.3-REVIEW-FIX.md to Phase 98"
files:
  - src/common/types/sidecarTransport.ts
  - src/common/types/ipc/rustInvoke.ts
  - src/backend/sidecar/sidecarRpc.ts
  - src-tauri/src/rust_dispatch.rs
---

## Problem

92.3-20 deleted the last TS callers of these channels (`launchrust/builders.ts`, `prepare.ts`, `launchAdapters.ts`,
`enginewine/launch.ts` select/end, the `knownFixes.ts` overrides, `info/wiki.ts` `getUmuId`, `info/recentGames.ts`) but left
each channel's constant, zod arg schema, `UNBOUNDED_RUST_CHANNELS` entry and Rust dispatch arm:

`RUST_INFO_RECENT_ADD`, `RUST_INFO_RECENT_REMOVE`, `RUST_INFO_UMU_GET`, `RUST_ENGINE_LAUNCH_SELECT`, `RUST_ENGINE_LAUNCH_END`,
`RUST_KNOWNFIX_LAUNCH_OVERRIDES`, `RUST_LAUNCH_SETUP_ENV_VARS`, `RUST_LAUNCH_SETUP_WRAPPER_ENV_VARS`, `RUST_LAUNCH_SETUP_WRAPPERS`,
`RUST_LAUNCH_KNOWN_FIX_ENV`, `RUST_LAUNCH_VERIFY_WINE_PREFIX`, `RUST_LAUNCH_PREPARE`, `RUST_LAUNCH_PREPARE_WINE_BEGIN`,
`RUST_LAUNCH_PREPARE_WINE_FINISH`, `RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH`.

The sidecar can still invoke each of them, including `launch_prepare`, `launch_prepare_wine_finish` (installs tools, runs
known-fix programs) and `launch_check_wine_before_launch` (a native dialog plus a wine download), though nothing in TS needs
that reach. The `UNBOUNDED_RUST_CHANNELS` prose in `sidecarRpc.ts` still documents several as live ("Eighteenth" through
"Twenty-second"). Some test files still name a few of the constants (`dialogOptionForwarding.test.ts`,
`engineWineShimSchedule.test.ts`, `launchUtils.shims.test.ts`, `knownFixes.shims.test.ts`, `steamFlows.test.ts`,
`steamRouter.test.ts`, `infoPortGate.ts`, `testHostServices.ts`).

## Solution

Retire each channel the way 92.3-20 retired the Steam probe pair: the constant, the schema, the `UNBOUNDED` entry and the
shell arm, then `pnpm gen:ipc-contract` and `pnpm check:ipc-contract`. Where a Rust-internal caller keeps the op alive (for
example `steambridge_dispatch.rs` uses `launch_check_wine_before_launch`), drop only the sidecar-facing wire and keep the
in-process function. Re-check each constant with `git grep -w` first.

Deferred out of the 92.3 review fixes because it is a cross-cutting wire retirement (TS constants and schemas, the generated
IPC contract and snapshot, the shell arms and the channel-parity and schedule gates that count them), not a defect fix, and
Phase 98 (shell cutover) replaces or deletes the remaining `sidecar/` surface.

## Owners after the 98 split

Updated by 98-13 (2026-12-18).

- **Retired by 98-13:** `RUST_INFO_RECENT_ADD`, `RUST_INFO_RECENT_REMOVE` and `RUST_INFO_UMU_GET`, on both sides (constant, schema,
  unbounded entry, shell arm). `rpc_info_recent_remove` stays: the sideload recents seam calls it in process. The handlers nothing
  called (`rpc_info_recent_add`, `rpc_info_umu_get`) went with their arms. 98-13 retired thirty-three channels in all (the cutover's own
  orphans as well), 299 to 266.
- **98.2 (the twelve launch-path channels):** `RUST_ENGINE_LAUNCH_SELECT`, `RUST_ENGINE_LAUNCH_END`, `RUST_KNOWNFIX_LAUNCH_OVERRIDES`,
  the four `RUST_LAUNCH_SETUP_*` and `RUST_LAUNCH_KNOWN_FIX_ENV` channels, `RUST_LAUNCH_VERIFY_WINE_PREFIX`, `RUST_LAUNCH_PREPARE`,
  `RUST_LAUNCH_PREPARE_WINE_BEGIN`, `RUST_LAUNCH_PREPARE_WINE_FINISH` and `RUST_LAUNCH_CHECK_WINE_BEFORE_LAUNCH`. They are listed in
  `ORPHANS_OWNED_LATER` (`src/backend/__tests__/rustInvokeOrphanCensus.test.ts`) with owner 98.2; retire each with the launch
  TypeScript 98.2 deletes, keeping any in-process function a Rust caller uses (`steambridge_dispatch.rs` uses
  `launch_check_wine_before_launch`). The census fails if one gains a caller or is retired without its entry going.

## Resolution

Closed by 98.2-02 (2026-12-19), commit `2c951e0bfb`: the twelve launch-path channels are retired, and with the three
98-13 retired (above) all fifteen are gone. Checked at the 98.2 close (98.2-25): no `RUST_*` constant of the fifteen is
left under `src/` or `src-tauri/`.
