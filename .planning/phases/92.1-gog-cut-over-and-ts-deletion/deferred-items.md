# Deferred items (92.1)

Out-of-scope failures met while executing a plan. Not fixed by the plan that found them.

## Found in 92.1-01 (2026-12-13)

All four fail on a tree whose GOG changes are confined to `gog_dispatch.rs`, the contract and the GOG crate's library slice. None touches GOG.

- `cargo test --bin gamelib-shell`: `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
  (`src/steamlaunch_dispatch.rs:2320`, answer `gamelibDelete: false`, expected `true`). Fails when run by name.
- `cargo test --bin gamelib-shell`: `steamsvc_dispatch::tests::a_download_that_dies_mid_body_leaves_the_final_name_alone_and_the_next_one_finishes`
  (`src/steamsvc_dispatch.rs:2260`, "the 4 bytes never reached the .part"). Fails when run by name.
- `pnpm exec jest meta/__tests__/genI18nGateScope.test.ts`: A-17 anti-rot, `src/frontend/screens/Library/storeLibraryVisibility.ts`
  is missing from the committed `meta/i18nForkTouchedFiles.json`.
- `pnpm exec jest meta/__tests__/updaterSigningKey.test.ts`: "wrong password exits non-zero and emits a line starting ::error::".

The working tree also carried uncommitted edits to `gamelib-i18n`, `gamelib-steaminstall` and `gamelib-steamlib` before this plan started; they were not staged by it.
