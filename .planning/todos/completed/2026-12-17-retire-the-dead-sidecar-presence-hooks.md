---
created: 2026-12-17
title: "Retire the sidecar presence hooks no runner defines (92.3 WR-06)"
area: launch
severity: minor
platform: any
ready: code
source: "92.3-REVIEW.md WR-06, deferred by 92.3-REVIEW-FIX.md to Phase 98"
files:
  - src-tauri/src/legendary_hooks.rs
  - src/backend/storeManagers/index.ts
  - src/backend/launchrust/funnelHooks.ts
  - src/common/types/ipc/sidecarInternal.ts
---

## Problem

After Phase 92.3 `buildLaunchHooks` returns `{}` for all five runners, so `StoreLaunchHooks.setPresence`, `clearPresence`,
`prepareLaunch` and `isOverlayEnabled` are defined by nobody, and the `set_presence` / `clear_presence` arms of the sidecar's
`launchManagerCall` always answer `false`. Rust still routes presence for `legendary`, `nile`, `sideload` and `steam` to the
sidecar (`RoutedHooks::presence_side` in `legendary_hooks.rs`), so every Play and every game exit for those runners crosses
the sidecar RPC pipe only to be told `false`. `presenceHookRunner` in `sidecarInternal.ts` exists only to admit those calls.
The `launch_facts`, `launch` and `sync_saves` arms accept only `runner: 'steam'`, and every Steam Play is `steamlaunch_play`,
so they are likely unreachable too.

## Solution

Make `presence_side` answer `unavailable` in Rust for the four runners with no sidecar call. Then delete
`presenceHookRunner`, the `set_presence` and `clear_presence` union members, the two `funnelHooks.ts` cases and the four
`StoreLaunchHooks` members; delete `buildLaunchHooks` if `launchHooks` ends up empty. Confirm the Steam-only arms have no
caller before removing them. Run `pnpm gen:ipc-contract` and `pnpm check:ipc-contract` if any channel schema changes.

Deferred out of the 92.3 review fixes because it is a surface deletion across the shell, the funnel and the sidecar schema
(a necessity finding, no defect), and Phase 98 (shell cutover) replaces or deletes the remaining `sidecar/` registrations.

## Owners after the 98 split

Updated by 98-13 (2026-12-18).

- **98.2** owns all of it (ROADMAP 98.2 SC1 names the presence-hook retirement): the Rust `presence_side` answer, the deletion of
  `presenceHookRunner`, the `set_presence` and `clear_presence` union members, the two `funnelHooks.ts` cases and the four
  `StoreLaunchHooks` members. Phase 98 itself changed none of it.

## Resolution

Done in 98.2-01 (2026-12-19). `RoutedHooks` answers `unavailable` for presence outside GOG and has no sidecar side; the
whole `launchManagerCall` channel, `presenceHookRunner`, `funnelHooks.ts` and `buildLaunchHooks` are deleted. The
Steam-only arms were confirmed unreachable and went with the channel; the funnel now refuses a Steam game at its entry.
`launchHookChannelRetired.test.ts` keeps the names out of code.

Closed by 98.2-01, commit `745b0ff9ec`.
