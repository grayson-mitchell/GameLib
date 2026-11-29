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
