# Phase 98.1 deferred items

Found during execution, outside the plan that found them.

- **98.1-01:** `node meta/lintScoped.cjs --tests` fails on one error:
  `src/backend/sidecar/__tests__/steamFlows.test.ts:108` `'SteamGameInfo' is defined but never used`
  (`@typescript-eslint/no-unused-vars`). The file was last changed by 98-13 (`e86b57833e`), before this
  phase. Not fixed: 98.1-01 does not touch it.
- **98.1-02 (likely defect, for 98.1-12 to 98.1-14):** a sideloaded game's library entry has no
  `install.install_path` (`build_entry`, `src-tauri/crates/gamelib-sideload/src/library.rs`), so
  `gameCommandFacts` answers `unavailable: 'refused'` for an installed sideload title and the Rust guard
  (`wine_cmd/command.rs`, `install_path` absent) logs and runs nothing. That covers `callTool` (winecfg,
  Run EXE) and `runWineCommandForGame` on darwin and linux, except a pending install. Read from the code and
  recorded in `golden/wine_facts/{callTool,runWineCommandForGame}/sideload-*-installed.json`; not checked in
  the running app. Not fixed: 98.1-02 only records.
- **98.1-03 (likely defect, for 98.1-15):** `shortcutInputs` takes `appName` and `runner` from `getGameInfo()`,
  not from the renderer's args, so a game no library holds is described wrongly. The Epic, GOG and Amazon
  sentinels send `appName: ''` (and GOG on Windows then asks `gog_executable` for `''`); the sideload and Steam
  `{}` sentinel sends no `appName` and no `runner`, which `ShortcutGame` cannot decode, so `addShortcut`,
  `removeShortcut`, `addToSteam`, `removeFromSteam` and `isAddedToSteam` would be refused as bad args.
  `shortcutsExists` alone uses the renderer's args. Recorded in `golden/shortcuts/*/*-win32-absent.json`; read
  from the goldens, not checked in the running app. The Rust builder has both values from the renderer, so
  98.1-15 should send those and record the difference as a deliberate delta.
- **98.1-03 (likely defect, for 98.1-15):** a sideloaded game's library entry has no `install.install_path`
  (same cause as the 98.1-02 item), so its shortcut request carries `executable` and no `installPath`
  (`golden/shortcuts/addShortcut/sideload-*-installed.json`). Whether that changes the icon the crate picks
  was not checked.
- **98.1-04:** `pnpm find-deadcode` fails on six new knip findings: unused exported types (`Effect`,
  `TreeEntry`, `WineChannel`) and one export (`WINE_CHANNELS`) in
  `src/backend/testUtils/shortcutInputsOracle/harness.ts` and
  `src/backend/testUtils/wineFactsOracle/harness.ts`. Neither file is touched by 98.1-04; the last commit to
  them is from 98.1-02/03. Not fixed: out of this plan's scope. CI will fail on it until a plan that touches
  those recorders drops the `export` keywords.
- **98.1-04:** `pnpm lint` fails on two errors in `src/common/types/ipc/rustInvoke.ts` (`dialogFilters`,
  `bounds`, lines 296 and 302), besides the `steamFlows.test.ts` one above. 98.1-04 does not touch the file.
- **Resolved by 98.1-05 (2026-12-19):** the 98.1-01 `steamFlows.test.ts` unused import, the 98.1-04
  `rustInvoke.ts` lint errors and the 98.1-04 knip findings in the two oracle harnesses. `pnpm lint` and
  `pnpm find-deadcode` are green.
- **98.1-10:** `pnpm backend-di-ceilings` fails on two new jest.mock violations from earlier plans:
  `src/backend/storeManagers/steam/__tests__/titleSettings.setKeys.test.ts` (1, added by 98.1-05) and
  `src/frontend/screens/Library/components/InstallModal/__tests__/installConfigWritesSetKeysOnly.test.tsx`
  (18, added by 98.1-08). The ratchet allows no new baseline entry ("remove it instead"), so neither was
  baselined, and rewriting the two suites is outside this plan. `.husky/pre-push` and `lint.yml` run this
  gate, so a push or CI run of the branch fails on it until the two suites drop `jest.mock`. The same run
  also showed a stale backend-file floor (259 against 258 since 98.1-09) and a stale `appshellModules`
  count; 98.1-10 lowered both.
- **Resolved by 98.1-11 (2026-12-19):** the 98.1-10 `pnpm backend-di-ceilings` item. Neither suite uses
  `jest.mock`: `titleSettings.setKeys.test.ts` names its platform through a new optional `platform` dependency
  of `createGameConfigs`, and `installConfigWritesSetKeysOnly.test.tsx` runs the real stores, helpers and
  preload over a fake `__TAURI_INTERNALS__.invoke`. The same 19 cases assert the same calls, now as the
  channel and arguments that leave the renderer. The gate passes with no baseline change.
- **Found by 98.1-11 (2026-12-19), not fixed (out of scope):** `cargo clippy --bin gamelib-shell --tests -- -D warnings`
  reports two `type_complexity` errors in `src-tauri/src/settings_native.rs` (the return type near line 390 and the test
  helper `save` near line 1707). The file is untouched by 98.1-11.
- **Resolved by 98.1-12 (2026-12-19):** the 98.1-11 clippy item. The two types are the aliases `ConfigWrite` and
  `Saved` in `settings_native.rs`; `cargo clippy --bin gamelib-shell --tests -- -D warnings` passes.
- **98.1-02 sideload item, checked by 98.1-12 (2026-12-19), still open:** none of the six channels 98.1-12 ported
  (the DXVK toggles and the Winetricks calls) reads `install.install_path`, so the port neither has the defect nor
  can fix it. It stays with `callTool` and `runWineCommandForGame` (98.1-14).
- **98.1-02 sideload item, resolved for `runWineCommandForGame` by 98.1-13 (2026-12-19):** Rust's
  `wine_facts::game_command_facts` takes the install path of a non-native sideload title from the folder of its
  recorded `executable` (absolute only; otherwise the command is still refused). The goldens
  `runWineCommandForGame/sideload-{darwin,linux}-installed` and `sideload-darwin-no-install-path` stay as recorded
  and the replay asserts the new answer. `callTool` (winecfg, Run EXE) still gathers in TypeScript and still has the
  defect until 98.1-14 moves it onto the same function. Proven by tests, not run in the app.
- **98.1-02 sideload item, resolved by 98.1-14 (2026-12-19):** `callTool` (winecfg, Run EXE) is native and gathers
  through `wine_facts::game_command_facts`, so an installed sideload title runs a tool from its executable's folder.
  The goldens `callTool/sideload-{darwin,linux}-installed` and `sideload-darwin-run-exe` stay as recorded and
  `every_call_tool_golden_replays` asserts the new answer. All the wine channels of the item are now fixed. Proven by
  tests, not run in the app. The separate 98.1-03 item on shortcut requests (98.1-15) stays open.
- **Found by 98.1-13 (2026-12-19), not fixed (out of scope):** `assertCommandParts` and `CommandShapeError`'s use of
  it (`src/backend/sidecar/rendererPathGuard.ts`) have no production caller, only their own test, and the file's
  header still says `runWineCommandForGame` uses it. The live guard is Rust's (`parse_run_for_game` and the
  crate's `assert_command_parts`).
