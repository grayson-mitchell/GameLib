---
created: 2026-12-10T12:00:00.000Z
title: "Retire the steam_api_pin_resolve and steamfiles_read_loginusers_offline_mode rustInvoke channels (no TS caller since 96-24)"
area: steam
files:
  - src/common/types/sidecarTransport.ts, src/common/types/ipc/rustInvoke.ts, src/backend/storeManagers/steam/localFiles/steamFilesTypes.ts (the two constants, channel lists, zod tuples and the steamfiles op-name entry), and the loginusers stub arm in localFiles/__tests__/fixtures/stubRustSteamFiles.ts
  - src-tauri/src/ipc_contract.rs (generated; pnpm gen:ipc-contract), src-tauri/src/rust_dispatch.rs (the two arms)
  - src-tauri/src/depot_dispatch.rs (rpc_steam_api_pin_resolve), src-tauri/src/steamfiles_dispatch.rs (rpc_steamfiles_read_loginusers_offline_mode), with their tests
  - src/backend/__tests__/depotChannelParity.test.ts, steamInstallPortComplete.test.ts, tauriShellSource.test.ts, src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts (channel counts and pins)
severity: minor
platform: any
ready: code
---

## Problem

96-24 deleted `bridge/steamApiPin.ts` and `bridge/steamOfflineMode.ts`, the last TypeScript callers of the
`steam_api_pin_resolve` and `steamfiles_read_loginusers_offline_mode` rustInvoke channels. The Rust bridge helper
resolves the pin and reads `loginusers.vdf` in process since 96-13 (the shell's helper ports call
`rpc_steam_api_pin_resolve` and the `gamelib-steamfiles` op directly), so nothing sends either channel over rustInvoke
any more. Both are still registered at every IPC layer: the TS constants and channel lists, the zod tuples, the
steamfiles op-name list, the generated contract, the shell's dispatch arms and the two `rpc_*` handlers.

## Fix

Retire both channels the way 90.2-26 retired the four steamlib channels: the TS constants, both channel lists, the
zod tuples, the steamfiles op-name entry, the generated contract entry, the `rust_dispatch.rs` arms, with the
channel-count tests lowered by two. Keep `gamelib_depot::steam_api_pin::resolve` and the `gamelib-steamfiles` op: the
helper ports call them in process, so the `rpc_*` handlers go only if the ports are rewired to the crate functions
first (the ports reach the pin through `depot_dispatch::rpc_steam_api_pin_resolve` today). Do it in 96.4 with the
family's channel retirement (D-05).

## Resolution

2026-12-12: Retired in 96.4-06 with the family's channel retirement (D-964-01): `steam_api_pin_resolve` and
`steamfiles_read_loginusers_offline_mode`. The pin resolver became the plain in-process `depot_dispatch::resolve_steam_api_pin`
before its handler went, so the bridge helper keeps its pinned `libsteam_api.dylib`; crate ops kept for Rust's in-process
callers; constants FORBIDDEN in `steamBridgeInstallPortComplete.test.ts`; `RUST_INVOKE_CHANNELS` 286 -> 275.
