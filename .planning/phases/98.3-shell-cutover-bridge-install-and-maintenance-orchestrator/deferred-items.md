# Phase 98.3 deferred items

## Failing tests before the phase (98.3-01 baseline)

none, baseline at 419f4ec14a: predates 98.3 list empty

Run from `src-tauri` on 2026-12-21, macOS arm64. The tree was 419f4ec14a plus 98.3-01's own tests and fixtures, with no
product code change.

- `cargo test --bin gamelib-shell`: 2096 passed, 0 failed, 2 ignored.
- `cargo test -p gamelib-steambridge -p gamelib-steaminstall -p gamelib-steamlaunch -p gamelib-app -p gamelib-launch`:
  182 suites, 2854 passed, 0 failed.

## Environment only: two jest reds in a fresh worktree

`sidecar/__tests__/appRootResolution.test.ts` and `sidecar/__tests__/bootstrap.test.ts` (one test each) fail where
`public/bin/arm64/darwin/legendary` has not been downloaded. They are not code failures: `pnpm download-helper-binaries`
did not fetch every binary in the 98.3-01 worktree.

A fresh worktree also needs `pnpm build:sidecar-sea`, `pnpm exec vite build` and `pnpm download-helper-binaries` before
`gamelib-shell` compiles (exit 101 otherwise).

## Found by 98.3-03

- `cargo clippy --bin gamelib-shell --tests -- -D warnings` fails on `too_many_arguments` (8/7) at
  `src-tauri/src/engine_dispatch.rs:302`. 98.3-03 did not touch the file; it passes with `-A clippy::too_many_arguments`.
- Flaky once, passed on rerun:
  `store_dispatch::tests::store_frame_queue_high_water_is_logged_once_per_crossing_and_never_drops_a_frame`.
- `storeManagers/steam/bridge/bridgeVerdict.ts` and `bridge/bridgeRoute.ts` have no production importer after 98.3-03;
  only their tests read them. No 98.3 plan names them for deletion.
