---
created: 2026-12-19T00:00:00.000Z
title: 'Retire the app_uninstall wire when 98.3 ports the macOS 32-bit recovery'
area: general
severity: minor
platform: any
ready: code
---

## Problem

98.2-10 moved the whole uninstall into the Rust shell. The one caller left in the sidecar is the macOS 32-bit recovery
flow (`src/backend/macArch/recovery.ts`), which reaches it over a temporary `rustInvoke` channel.

## Solution

Phase 98.3 ports `src/backend/macArch/recovery.ts` to Rust, where it calls `uninstall_native::uninstall_in_process`
directly. In the same change delete:

- `RUST_APP_UNINSTALL` (`src/common/types/sidecarTransport.ts`), its place in the channel list and in
  `UNBOUNDED_RUST_CHANNELS` (`src/backend/sidecar/sidecarRpc.ts`);
- its zod tuple `appUninstallRequest` (`src/common/types/ipc/rustInvoke.ts`), then regenerate with
  `pnpm gen:ipc-contract`;
- its arm in `src-tauri/src/rust_dispatch.rs` and `rpc_app_uninstall`, `app_uninstall_over` and
  `app_uninstall_request` in `src-tauri/src/uninstall_native.rs`, with their tests;
- the count pins the three channel censuses moved for it (dated 98.2-10).

## Closed

Closed by plan 98.3-12 (2026-12-21): the TS 32-bit recovery is deleted and the `app_uninstall` wire is retired on both sides.
`uninstall_in_process` stays; the shell's 32-bit offer uses it.
