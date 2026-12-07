# Phase 89 deferred items

## From 89-03 (out of scope, not caused by that plan)

- `src/backend/testUtils/shortcutsIconGeometry/__tests__/iconGeometry.oracle.test.ts` fails on a darwin checkout with
  `icon_geometry: MANIFEST.json is missing` (raised from `iconGeometryGoldens.ts:182`). The golden manifest is not tracked in
  this working tree. Found while running `pnpm exec jest src/backend/testUtils` as a wider check; it is unrelated to the Steam
  library seam and was not touched.

## From 89-06 (out of scope, not caused by that plan)

- `src/backend/__tests__/humbleFixtureRedaction.test.ts` fails two tests ("no committed Humble fixture carries a secret or an
  identity" and the `recorded/real` operator-account capture) over the untracked
  `src-tauri/crates/gamelib-humble/tests/fixtures/recorded/real/` directory that was already in the working tree when 89-06
  started. Found while running `npx jest src/backend/__tests__` as a wider check; it is a Humble (Phase 94) matter and was not
  touched. The `iconGeometry.oracle.test.ts` failure noted above is also still present.

## From 89-12 (out of scope, not caused by that plan)

- `cargo clippy --bin gamelib-shell -- -D warnings` exits non-zero at HEAD with 12 errors in files 89-12 did not touch:
  `login_window/devtools.rs` (5), `login_window/humble_open.rs` (2), `login_window/humble_helpers.rs` (1),
  `store_embed/state.rs` (2, `type_complexity`), `native_gamepad_shape.rs` (1) and `shell_state.rs` (1). None is in
  `steamlib_dispatch.rs`, `rust_dispatch.rs`, `main.rs` or `ipc_contract.rs`, and the `-D warnings` run reports no error
  naming a steamlib line. The plan's Task 3 verify line (`cargo clippy --bin gamelib-shell -- -D warnings`) cannot go green
  until they are fixed.
- `cargo fmt --check` from `src-tauri/` exits non-zero at HEAD on `src/ipc_contract.rs` alone (208 hunks): the generated file is
  not rustfmt-shaped and `gen:ipc-contract` does not format it. The CI gate for that file is `pnpm check:ipc-contract`. The
  hand-written shell files 89-12 touched (`steamlib_dispatch.rs`, `rust_dispatch.rs`) pass `rustfmt --check`, and
  `cargo fmt -p gamelib-steamlib --check` passes.

## From 89-15 (out of scope, not caused by that plan)

- `src/backend/storeManagers/steam/bridge/drm/__tests__/valveClient.test.ts` fails "rejects a symlink entry" on this checkout
  (`Expected substring: "regular file"`, received `unzip extraction failed`): the host `unzip` refuses the fixture archive before
  the symlink check is reached. It touches neither the library mirror nor the poll handler. Found while running
  `pnpm exec jest src/backend/storeManagers/steam`.
- `pnpm find-deadcode` (the knip ratchet) fails at HEAD on one finding 89-15 did not cause:
  `types | src/common/types/sidecarTransport.ts | transport.RustSteamLibChannel`. The type was added by 89-12
  (`0e5840825`) and nothing imports it; 89-16 to 89-19 may use it for the shims, otherwise drop the export or tag it `@public`.
  The two findings 89-15 did cause (`GOLDEN_ROOT` in the oracle harness, once the poll-events oracle that imported it was
  deleted, and the `SteamLibraryUpdateChange` type) were fixed in its Task 3 commit.
- `meta/__tests__/rustTestWorkflow.test.ts` fails "rejects a workflow whose step is conditional" (a predicate test over
  `.github/workflows`); `.github` is untouched by Phase 89 work. Found with `pnpm exec jest src/backend/__tests__ src/common meta`.
