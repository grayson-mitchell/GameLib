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
