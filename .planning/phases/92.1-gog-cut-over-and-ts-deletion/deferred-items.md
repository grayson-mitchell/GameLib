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

## Found in 92.1-06 (2026-12-13)

Both fail on a tree whose changes are confined to the GOG mirror, its listeners and their schedule rows. Neither touches them.

- `pnpm exec jest src/backend/sidecar/__tests__/invokeReturnValueSweep.test.ts`: "extracts exactly 17 channels total" received 15 and
  "runnerMisc has exactly 10 channels" received 8. It scans `runnerAuthFlowRegistration.ts` and `runnerMiscFlowRegistration.ts`, which this
  plan did not edit.
- `pnpm exec jest src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts`: the Steam bridge helper integration suite
  (36 s) fails in the full `src/backend` run.

## Found in 92.1-07 (2026-12-13)

Not failures: things the router pair leaves for a later 92.1 plan, found while writing it.

- `GogRouterLibrary.getExecutable` is async (Rust answers over a channel), where the TS `GOGLibraryManager.getExecutable` was sync.
  `humbleshortcuts/shortcuts.ts`'s `gogExecutable` (line ~122) returns it unawaited into `gameInput.gogExecutable`, so with the router
  constructed (92.1-10) the Windows shortcut input would be a Promise. It needs `await` (and `gogExecutable` to become async), but
  `@typescript-eslint/await-thenable` (recommendedTypeChecked) refuses the `await` while `libraryManagers.gog` is still typed as the sync
  TS manager, so the edit belongs to 92.1-10 (the switch) or 92.1-16 (the slot's type). The same holds for `refreshInstalled`
  (`protocol.ts`, called unawaited, now returns a Promise) and `checkForOfflineInstallerChanges` (`engineWineResolvers.ts` already awaits).
- `changeGameInstallPath` has no Rust op: filed as `.planning/todos/pending/2026-12-13-gog-change-install-path-has-no-rust-op.md`.
- The member-surface guard in `gogRouter.test.ts` carries `PENDING_MEMBER_CALLERS` for five caller rows the router does not serve:
  `dispatch.ts` `getCyberpunkMods` / `setCyberpunkModConfig` (92.1-09), `bootstrap.ts` `syncQueuedPlaytime` (92.1-10), `save_sync.ts`
  `getSaveSyncLocation` / `readInfoFile` (92.1-14; 92.1-16 deletes the file). A row whose call is gone is not an error, so those plans
  need not touch the test; 92.1-16 should delete the constant when it empties.
