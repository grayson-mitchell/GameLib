# Phase 95 deferred items

Out-of-scope discoveries logged by executors. Not fixed by the plan that found them.

## 95-01

- `src-tauri` `cargo test --bin gamelib-shell`:
  `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`
  fails on the operator's Mac (`left: gamelibDelete false, right: gamelibDelete true`). Its scripted library entry sits at
  `/usr/share/steam/steamapps/common/Dota`, and `gamelib_steaminstall::location::steam_libraries` adds `SYSTEM_STEAM_LIBRARY`
  on Linux only (`cfg!(target_os = "linux")`). Code path untouched by 95-01 (`steamlaunch_dispatch.rs`, `location.rs`);
  not verified against HEAD with a second build, so "pre-existing" rests on that reading. 1211 other shell tests pass.
