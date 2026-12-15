# Phase 95 deferred items

Out-of-scope discoveries logged by executors. Not fixed by the plan that found them.

## 95-01

- `src-tauri` `cargo test --bin gamelib-shell`:
  `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
  fails on the operator's Mac (`left: gamelibDelete false, right: gamelibDelete true`). Its scripted library entry sits at
  `/usr/share/steam/steamapps/common/Dota`, and `gamelib_steaminstall::location::steam_libraries` adds `SYSTEM_STEAM_LIBRARY`
  on Linux only (`cfg!(target_os = "linux")`). Code path untouched by 95-01 (`steamlaunch_dispatch.rs`, `location.rs`);
  not verified against HEAD with a second build, so "pre-existing" rests on that reading. 1211 other shell tests pass.

## 95-15

- `pnpm find-deadcode` fails on seven `types` findings that are not in `meta/knip-baseline.txt` and are identical at the
  95-14 head (`232a264c1`, checked in a throwaway worktree): `ManagedScanAnswer`, `SteambridgeCliContract`,
  `WalkedImporterPe`, `WalkedRuntimeDll` (`meta/gamelibSteambridgeCli.ts`), `PeDelayImportScanResult`
  (`src/backend/scanners/scanTypes.ts`), `AnonymousClientSlice` (`src/backend/storeManagers/steam/session/anonPics.ts`),
  `ManagedPeSpec` (`src/backend/testUtils/steamBridgeOracle/treeSpec.ts`). None is imported outside its own file; not
  caused by 95-15 (which cleared the one `runtimeLoadedSteamApiMarker` export finding by deleting `importParse.ts`).
  Fix: un-export them or tag `@public`.
