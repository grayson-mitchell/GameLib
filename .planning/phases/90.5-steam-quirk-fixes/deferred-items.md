# Deferred items, phase 90.5

## From 90.5-20 (2026-12-21): gamelib-shell is red in the phase gate, outside this plan

Found by the 90.5-20 T3 phase gate. `git diff f44ee7f51b HEAD -- src-tauri/src` is empty (90.5-20 changed only
`gamelib-steamlaunch`), so none of the three comes from this plan. Not fixed here.

- `cargo test -p gamelib-shell steamlaunch_dispatch`: 33 passed, 1 failed,
  `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` (`src/steamlaunch_dispatch.rs:2799`,
  left `{delegated: true, gamelibDelete: false}`, right `{delegated: false, gamelibDelete: false}`). Cause not
  investigated.
- `cargo clippy -p gamelib-shell --all-targets -- -D warnings`: `clippy::too_many_arguments` (8/7) on `build_ctx`
  (`src-tauri/src/engine_dispatch.rs:303`). With that one lint allowed, clippy reports nothing else.
- `cargo fmt -p gamelib-shell -- --check`: diffs in `src-tauri/src/ipc_contract.rs` and `src-tauri/src/main.rs`.
