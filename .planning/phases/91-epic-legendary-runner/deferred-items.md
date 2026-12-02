# Phase 91 deferred items

Out-of-scope discoveries, logged and not fixed by the plan that found them.

## Found by 91-06

- `pnpm find-deadcode` (knip ratchet) fails on findings introduced by 91-03, none in 91-06's files:
  - `meta/legendaryRedact.ts`: exports `joinPipe`, `redactText`; types `PlaceholderName`, `ReplaceCounts`
  - `meta/captureLegendaryTranscripts.ts`: reported as an unused file
  - Fix: tag the justified exports `@public` (or make them module-private), and register the capture tool as a knip entry (it runs through `pnpm capture:legendary`).

## Found by the wave 3 post-merge test gate (orchestrator, 2026-11-29)

Full `pnpm exec jest` after 91-10: 4 suites failed. One was phase 91's own (the rust-test.yml anchor, fixed). The other
three are outside phase 91's files and are not caused by it:

- `src/backend/testUtils/shortcutsIconGeometry/__tests__/iconGeometry.oracle.test.ts`: the `icon_geometry` goldens and
  MANIFEST are absent on `main` as well (left by 94-24); record with `GAMELIB_WRITE_SHORTCUTS_GOLDEN=1` on a Mac.
- `meta/__tests__/shimAbiGate.test.ts`: `zig cc` spawn fails with `Unknown system error -88` (local toolchain).
- `src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts` "rejects a symlink entry": got
  `unzip extraction failed` instead of `regular file` (local unzip behaviour).

## Found by 91-19

- `cargo fmt --check` in `src-tauri` fails on the generated `src/ipc_contract.rs` (209 hunks) at HEAD and before 91-19: the
  generator does not emit rustfmt style and CI runs no `cargo fmt` step. 91-19's own Rust files are `rustfmt --check` clean.
  Do not run `cargo fmt` over the crate: it rewrites the generated file and `pnpm check:ipc-contract` then goes red.
- `cargo clippy --bin gamelib-shell -- -D warnings` fails on 12 `type_complexity` and similar warnings in files 91-19 did not
  touch (`store_embed/state.rs` among them); the shell holds its clippy debt in `meta/clippyRatchet.cjs`, not `-D warnings`.
  91-19's `legendary_dispatch.rs` adds none (checked with `cargo clippy --bin gamelib-shell --tests`).
- Same two suites as above still fail on this machine: `iconGeometry.oracle.test.ts` and `valveClient.test.ts`.
