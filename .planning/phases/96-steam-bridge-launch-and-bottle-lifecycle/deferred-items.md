# Deferred items (phase 96)

## Found during 96-13 (2026-12-10), out of scope

- `cargo test --bin gamelib-shell` runs 1257 tests; one fails and is not touched by 96-13:
  `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
  (`src-tauri/src/steamlaunch_dispatch.rs:2318`, a `getSteamDeleteRoute` expectation). 96-13 changed nothing in
  `steamlaunch_dispatch.rs`, the delete route or the Steam launch crates. Not investigated further.
- `cargo clippy --bin gamelib-shell -- -D warnings` reports 12 errors in files 96-13 did not touch
  (`login_window/devtools.rs`, `login_window/humble_open.rs`, `login_window/humble_helpers.rs`, `native_gamepad_shape.rs`,
  `store_embed/state.rs`, `shell_state.rs`). The plan's verify clippy-checks the crate only, which is clean.
