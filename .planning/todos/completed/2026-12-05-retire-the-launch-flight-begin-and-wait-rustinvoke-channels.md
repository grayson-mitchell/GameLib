---
created: 2026-12-05T12:00:00.000Z
title: "Retire the launch_flight_begin and launch_flight_wait rustInvoke channels (no TS caller since 90.2-25)"
area: steam
files:
  - src/common/types/sidecarTransport.ts (RUST_LAUNCH_FLIGHT_BEGIN, RUST_LAUNCH_FLIGHT_WAIT and the channel list)
  - src/common/types/ipc/rustInvoke.ts (the two zod tuples)
  - src/backend/sidecar/sidecarRpc.ts (RUST_LAUNCH_FLIGHT_WAIT in the unbounded list)
  - src-tauri/src/ipc_contract.rs (generated; regenerate with pnpm gen:ipc-contract)
  - src-tauri/src/rust_dispatch.rs (the two arms)
  - src-tauri/src/launch_dispatch.rs (rpc_launch_flight_begin, rpc_launch_flight_wait and their tests)
  - src/backend/__tests__/tauriShellSource.test.ts, src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts, src/backend/__tests__/dialogOptionForwarding.test.ts (channel counts and pins)
severity: minor
platform: any
ready: code
---

## Problem

90.2-25 deleted `launchFlightBegin`, `launchFlightWait` and the `createRustLaunchFlights` glue: their last TS callers
died with `launchDispatch.ts`. The Rust Play op leads and joins flights in process (`gamelib-steamlaunch`'s
`FunnelFlights` over `gamelib-launch`'s `LaunchFlights`), so nothing sends `launch_flight_begin` or
`launch_flight_wait` over rustInvoke any more. The two channels are still registered at every IPC layer: the TS
constants and channel list, the zod tuples, the sidecar's unbounded list, the generated contract, the shell's
dispatch arms and the `rpc_launch_flight_*` handlers.

`launch_flight_end` stays: the TS bridge branch ends the flight Rust adopted for it (`deletedBy` 97).

90.2-27 (the phase's docs-and-gate close-out) did not retire them, because an IPC contract change in the plan that
proves the release candidate's head would land untested code right before 90.2-28's signed build. Recorded in the
90-CONTEXT `90.2 execution amendments`.

## Fix

Retire both channels the way 90.2-26 retired the four steamlib channels: the TS constants, both channel lists, the
zod tuples, the generated contract entry, the `rust_dispatch.rs` arms and the `rpc_launch_flight_begin` /
`rpc_launch_flight_wait` handlers, with the channel-count tests lowered by two (`RUST_INVOKE_CHANNELS` and the router
arms 250 -> 248). Keep the `gamelib-launch` crate ops `launch_flight_begin` / `launch_flight_wait` and their
`single_flight.rs` tests if an in-process caller still uses them; drop them only if none does. Do it as a quick task
after 90.2 closes, or with Phase 97's `launch_flight_end` retirement at the latest.

## Resolution

2026-12-12: Retired in 96.4-06 with the family's channel retirement (D-964-01): `launch_flight_begin` and `launch_flight_wait`.
Crate ops kept for Rust's in-process callers (`FunnelFlights` in `gamelib-steamlaunch`); `launch_flight_end` stays for Phase 97;
constants FORBIDDEN in `steamBridgeInstallPortComplete.test.ts`; `RUST_INVOKE_CHANNELS` 286 -> 275.
