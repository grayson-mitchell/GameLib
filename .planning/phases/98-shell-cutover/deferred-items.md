# Phase 98 deferred items

Out-of-scope discoveries logged by executors. Each is pre-existing at the HEAD a plan started from and is not caused by that plan.

## Found by 98-01 (2026-12-18)

1. **`cargo fmt --all --check` fails at HEAD on files no 98 plan owns.** `src-tauri/src/ipc_contract.rs` (generated: `pnpm gen:ipc-contract` writes long match arms rustfmt wants wrapped, so the generator and rustfmt disagree and `check:ipc-contract` goes stale if the file is formatted), `src-tauri/src/main.rs` (the `mod` order and one long string in a test) and `src-tauri/src/downloads_dispatch.rs`. Plan verify blocks that chain `cargo fmt --all --check` after `pnpm gen:ipc-contract` cannot go green. 98-01 checked its own Rust files with `rustfmt --check --edition 2021 <files>` instead. Later plans should do the same, or a plan should teach the generator to emit rustfmt-clean output.
2. **`steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on this macOS machine** (`gamelibDelete` is `false`, the test expects `true` for a `/usr/share/steam/...` install path with `enableSteamNativeDelete`). The test file is untouched by 98-01 and the failure does not involve any 98 code; it looks platform-dependent. Everything else in `cargo test --bin gamelib-shell` passes (1759 passed, 1 failed).
