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
