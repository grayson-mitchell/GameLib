---
phase: quick-261231-cdj
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  # Task 1
  - src-tauri/crates/gamelib-steaminstall/src/bridge_contents.rs
  - src-tauri/crates/gamelib-steaminstall/src/lib.rs
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
  - src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs
  - src-tauri/crates/gamelib-steambridge/src/ops.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_uninstall.rs
  - src-tauri/crates/gamelib-steambridge/tests/maintenance_log_hygiene.rs
  - src-tauri/crates/gamelib-app/src/uninstall.rs
  - src-tauri/crates/gamelib-app/src/uninstall/steam.rs
  - src-tauri/crates/gamelib-app/src/mac32.rs
  - src-tauri/crates/gamelib-app/tests/golden_uninstall.rs
  - src-tauri/src/uninstall_native.rs
  - src-tauri/src/move_native.rs
  - src-tauri/src/steamlaunch_dispatch.rs
  - src-tauri/src/steambridge_dispatch.rs
  - src-tauri/src/inprocess_args.rs
  - src-tauri/src/ipc_contract.rs
  - src/common/types/steam.ts
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/nativeChannels.json
  - src/common/types/ipc/ipcSchemaSnapshot.json
  - src/frontend/screens/Game/GamePage/actions/bridgeBottle.ts
  - src/frontend/screens/Game/GamePage/actions/steamUninstallConfirm.ts
  - src/frontend/screens/Game/GamePage/actions/__tests__/bridgeBottle.test.ts
  - src/frontend/screens/Game/GamePage/actions/__tests__/steamUninstallConfirm.test.ts
  - src/frontend/components/UI/BridgeBottleChoice/index.tsx
  - src/frontend/components/UI/BridgeBottleChoice/index.scss
  - src/frontend/components/UI/UninstallModal/index.tsx
  - src/frontend/components/UI/UninstallModal/__tests__/bridgeBottle.test.tsx
  - src/frontend/components/UI/UninstallModal/__tests__/bottleToggle.test.tsx
  - src/frontend/state/SteamRequestNotice.ts
  - src/frontend/state/__tests__/SteamRequestNotice.test.ts
  - src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx
  - src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx
  - public/locales/en/gamelib.json
  - meta/i18nCatalogPresenceBaseline.json
  - meta/i18nGateScope.json
  - meta/i18nForkTouchedFiles.json
  - meta/__tests__/genI18nGateScope.test.ts
  # Task 2
  - src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs
  - src-tauri/crates/gamelib-steambridge/src/install/flow.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_install_flow.rs
  - src-tauri/crates/gamelib-steambridge/tests/install_log_hygiene.rs
  # Task 3
  - src-tauri/crates/gamelib-steambridge/tests/golden_remove_all_copies.rs
  - src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_install_route.rs
  - src-tauri/src/steam_bridge_native.rs
  - src/frontend/screens/Game/GamePage/actions/steamInstalls.ts
  - src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts
  - src/frontend/screens/Game/GamePage/actions/__tests__/steamInstalls.test.ts
  - src/frontend/screens/Game/GamePage/components/InstallTab/SteamInstallsConfirm.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts
  - .planning/todos/completed/2026-12-30-uninstall-deletes-a-bridge-bottle-holding-other-files.md
files_deleted:
  - .planning/todos/pending/2026-12-30-uninstall-deletes-a-bridge-bottle-holding-other-files.md
autonomous: true
requirements: [QUICK-261231-cdj]

estimate:
  tokens: 260000
  raw_tokens: 260000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "The uninstall box of a Steam bridge game names every folder that the scan found in its bottle beyond the game GameLib installed. A normal bridge bottle lists nothing."
    - "When the bottle cannot be read completely, when a limit of the scan is hit, and when the check fails or answers something malformed on macOS, the box says that the bottle could not be checked. None of these reads as \"nothing found\"."
    - "The box always says that saves in the bottle are deleted whenever the bottle is going to be deleted."
    - "The user can keep the bottle. Keep is preselected when something was found or the check was incomplete. Keeping removes the game's folder and manifest, nothing else, and the title reads uninstalled."
    - "A bottle that holds something the user was not shown is not deleted. The uninstall then removes nothing and a notice says why."
    - "\"Remove all Steam installs\" shows the same findings, offers the same choice and has the same refusal."
    - "Reinstalling into a kept bottle never deletes what was kept, also when the install ends in the CEG or the win64 dead end."
    - "The scan starts no process, writes nothing, follows no link and ends within its limits. No found name reaches a log line."
  artifacts:
    - path: "src-tauri/crates/gamelib-steaminstall/src/bridge_contents.rs"
      provides: "the one read-only scan of a bridge bottle, its report type and the rule that compares two reports"
      contains: "pub fn scan_bridge_bottle"
    - path: "src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs"
      provides: "the check right before the bottle is deleted, and the removal that keeps the bottle"
      contains: "contents-changed"
    - path: "src-tauri/src/steamlaunch_dispatch.rs"
      provides: "getSteamDeleteRoute answers the bridge bottle and its report"
      contains: "bridgeBottle"
    - path: "src/frontend/screens/Game/GamePage/actions/bridgeBottle.ts"
      provides: "the strict, fail-closed reading of a report in the renderer"
      contains: "parseBottleContents"
    - path: "src/frontend/components/UI/BridgeBottleChoice/index.tsx"
      provides: "the findings, the keep choice and the saves line, used by both boxes"
      contains: "bottleHoldsMore"
    - path: ".planning/todos/completed/2026-12-30-uninstall-deletes-a-bridge-bottle-holding-other-files.md"
      provides: "the closed todo with its progress note"
  key_links:
    - from: "src/frontend/components/UI/UninstallModal/index.tsx"
      to: "src-tauri/src/steamlaunch_dispatch.rs"
      via: "readSteamDeleteRoute -> window.api.getSteamDeleteRoute -> scan_bridge_bottle"
      pattern: "readSteamDeleteRoute"
    - from: "src/frontend/components/UI/UninstallModal/index.tsx"
      to: "src-tauri/src/uninstall_native.rs"
      via: "window.api.uninstall(…, true, { keep, contents }): the report the box showed"
      pattern: "bridgeBottle"
    - from: "src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs"
      to: "src-tauri/crates/gamelib-steaminstall/src/bridge_contents.rs"
      via: "scan again right before engine_bottle_remove_bridge, refuse when it holds more than was shown"
      pattern: "scan_bridge_bottle"
    - from: "src-tauri/crates/gamelib-steambridge/src/install/flow.rs"
      to: "src-tauri/crates/gamelib-steaminstall/src/bridge_contents.rs"
      via: "both install dead ends scan before they delete the bottle"
      pattern: "scan_bridge_bottle"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs"
      to: "src-tauri/crates/gamelib-steaminstall/src/bridge_contents.rs"
      via: "SteamInstall.bottle_contents, filled only with bottle"
      pattern: "scan_bridge_bottle"
---

<objective>
Uninstalling a Steam bridge game deletes its whole `GameLibSteamBridge-<appId>` bottle. A modded copy or another game that the user put in
there, and that GameLib does not know about, goes with it without a word. This plan looks into the bottle first, names what it finds in the
uninstall box, lets the user keep the bottle, and refuses to delete a bottle that holds something the box did not show. "Remove all Steam
installs" gets the same check.

Purpose: nobody loses files with an uninstall that never mentioned them.
Output: one scan in Rust used by every path that deletes a bridge bottle, the choice in both boxes, a removal that keeps the bottle, and the
source todo closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
Read this plan. Nothing else from `.planning/`, and not `.planning/STATE.md`.

**Safety, above everything else.** Never run anything against real bottles, games or Steam. Tests use temp dirs and fakes. Do not start
GameLib. Do not touch secrets or the keychain.

**Worktree preparation, once.** Paths are relative to the checkout root and every command starts there (cargo in `src-tauri`).
1. `pnpm install` when `node_modules` is missing.
2. `gamelib-shell` compiles only when `build/` exists: run `pnpm exec vite build 2>&1 | tail -5` once.
3. Make empty stand-ins, under the gitignored `build/bin/`, for the files and the folder that `src-tauri/tauri.macos.conf.json` names.
4. Use the worktree's own `src-tauri/target`. The commands below drop any `CARGO_TARGET_DIR`, because a target folder shared between
   worktrees runs stale test binaries. When it is slow, set a private one of your own for the run.
Never use `git stash`. Commit only this plan's files, after each task. Do not run `graphify update .` in the worktree; say in the SUMMARY that
it is owed in the main checkout. Print only failures and the summary line of a test run.

**The design, settled.**

*The report.* `BottleContents { found: string[], complete: boolean }`. `found` holds paths relative to the bottle, `/`-separated, sorted, as
`drive_c/Games/Foo`. `complete: false` means "could not check everything". The TypeScript name is `BridgeBottleContents`.

*The rule for deleting, one function, used by every path.* The bottle is scanned again right before it is deleted. It goes only when
everything found now was in the report the user saw, and when the scan is complete now or the user was told that it was not. So content that
went away since is fine, content that is new refuses, and a caller that shows no report (the 32-bit Mac reinstall, an unconfirmed call, the
install dead ends) may delete only a bottle that scans complete and empty.

*What a normal bridge bottle holds.* It is made by `cxbottle --create --template win10_64` or by `wineboot -i` of the built-in engine. The set
comes from CrossOver's `wine.inf`, from GameLib's own writers (`provision.rs`, `drm/stage.rs`, `redist/`, the depot writer) and from the
installers in Steam's redistributables app 228980. Names are compared with `gamelib_safety::safe_path::fold_key` (case and Unicode form
ignored).

| Folder | Normal, not reported | Looked into | Everything else |
| --- | --- | --- | --- |
| the bottle | all of it but `drive_c` (`cxbottle.conf`, `*.reg`, `dosdevices`, `.gamelib-restore`, `gamelib-shared-redists.json`) | `drive_c` | never reported |
| `drive_c` | `windows`, `ProgramData`, loose files (old Visual C++ installers leave some) | `Program Files`, `Program Files (x86)`, `users` | a folder that is not empty is reported |
| `Program Files`, `Program Files (x86)` | `Common Files`, `Internet Explorer`, `Windows Media Player`, `Windows NT`, `Microsoft XNA`, `OpenAL`, `AGEIA Technologies`, `NVIDIA Corporation`, `Microsoft.NET`, `dotnet`, `Reference Assemblies`, `MSBuild`, loose files | `Steam` | a folder that is not empty is reported |
| `Steam`, in both | `appcache`, `bin`, `clientui`, `config`, `controller_base`, `depotcache`, `dumps`, `friends`, `graphics`, `legacycompat`, `logs`, `music`, `package`, `public`, `resource`, `servers`, `skins`, `steam`, `steamui`, `tenfoot`, `userdata`, loose files | `steamapps` | a folder that is not empty is reported |
| `steamapps` | `downloading`, `temp`, `shadercache`, `gamelib-delta` (GameLib's own update journal, `gamelib-depot/src/delta.rs`), loose files | `common` | a folder that is not empty is reported |
| `common` | the game's own folder (from its manifest), `Steamworks Shared`, `.DS_Store` | nothing | folders that are not empty, and files, are reported |
| `users/<name>` | loose files, `AppData` apart from `AppData/Local/Programs`, `Application Data`, `Local Settings`, `Temp` | every other folder, and `AppData/Local/Programs` | a child folder of those that holds an `.exe` within 3 levels is reported |

The orchestrator compared this table with a read-only listing of the 36 real bridge bottles on this Mac (2026-12-31): nothing in them falls
outside it. In a CrossOver bottle `users/crossover/{Documents,Downloads,Music,Pictures,Videos}` are links to the Mac's own folders: they are not
followed and not reported, and that is right, because deleting the bottle does not delete what they point to. Seed such links in the normal-bottle test.

A launcher that a game's own installer put in `Program Files` (Ubisoft, Rockstar) is reported. That is right: other games can live in it. Not
looked into, and said so in the SUMMARY: `windows`, `ProgramData`, the rest of `AppData`, mods inside the game's own folder.

*Saves.* They are not detected. Whenever the bottle will be deleted, both boxes say that saves in it go, with the texts that exist
(`uninstall.removeBottleWarning`, `steam.uninstall.removeAllInstallsBottle`).

*A kept bottle, checked in the code.* A reinstall uses it as it is (`is_bridge_bottle_ready`; `provision::discard` removes only a bottle that
the same run created). Without the game's manifest `find_bridge_install_bottle` answers `None`, so the title reads uninstalled, and the refresh
only reads such bottles. No sweep deletes orphan bottles. The two install dead ends in `install/flow.rs` (`ceg_dead_end`, `win64_no_shim`) DO
delete the whole bottle, so a reinstall could lose what was kept: Task 2 closes that. GameLib has no later button that deletes a kept bottle;
the box says that CrossOver can.

*The gap that stays.* Between the last scan and the deletion the engine stops the wineserver and runs `cxbottle --delete`, a few seconds. The
engine crate cannot depend on the Steam crates, so this is accepted and recorded (T-cdj-12).
</context>

<tasks>

<task type="tracer">
  <name>Task 1: The uninstall box names what else is in the bottle, and a bottle that changed since is not deleted</name>
  <files>src-tauri/crates/gamelib-steaminstall/src/bridge_contents.rs, src-tauri/crates/gamelib-steaminstall/src/lib.rs, src-tauri/crates/gamelib-steampoll/src/acf_copies.rs, src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs, src-tauri/crates/gamelib-steambridge/src/ops.rs, src-tauri/crates/gamelib-steambridge/tests/golden_uninstall.rs, src-tauri/crates/gamelib-steambridge/tests/maintenance_log_hygiene.rs, src-tauri/crates/gamelib-app/src/uninstall.rs, src-tauri/crates/gamelib-app/src/uninstall/steam.rs, src-tauri/crates/gamelib-app/src/mac32.rs, src-tauri/crates/gamelib-app/tests/golden_uninstall.rs, src-tauri/src/uninstall_native.rs, src-tauri/src/move_native.rs, src-tauri/src/steamlaunch_dispatch.rs, src-tauri/src/steambridge_dispatch.rs, src-tauri/src/inprocess_args.rs, src-tauri/src/ipc_contract.rs, src/common/types/steam.ts, src/common/types/ipc/native.ts, src/common/types/ipc/nativeChannels.json, src/common/types/ipc/ipcSchemaSnapshot.json, src/frontend/screens/Game/GamePage/actions/bridgeBottle.ts, src/frontend/screens/Game/GamePage/actions/steamUninstallConfirm.ts, src/frontend/screens/Game/GamePage/actions/__tests__/bridgeBottle.test.ts, src/frontend/screens/Game/GamePage/actions/__tests__/steamUninstallConfirm.test.ts, src/frontend/components/UI/BridgeBottleChoice/index.tsx, src/frontend/components/UI/BridgeBottleChoice/index.scss, src/frontend/components/UI/UninstallModal/index.tsx, src/frontend/components/UI/UninstallModal/__tests__/bridgeBottle.test.tsx, src/frontend/components/UI/UninstallModal/__tests__/bottleToggle.test.tsx, src/frontend/state/SteamRequestNotice.ts, src/frontend/state/__tests__/SteamRequestNotice.test.ts, src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx, src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json, meta/i18nGateScope.json, meta/i18nForkTouchedFiles.json, meta/__tests__/genI18nGateScope.test.ts</files>
  <read_first>
    `src-tauri/crates/gamelib-steaminstall/src/bridge_facts.rs` (whole); `src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs`
    (whole); `src-tauri/crates/gamelib-app/src/uninstall/steam.rs` from `BridgeRequest` on; `uninstall_channel_request` in
    `src-tauri/src/uninstall_native.rs`; `delete_route_answer`, `get_steam_delete_route`, `delete_route_reply` and their tests in
    `src-tauri/src/steamlaunch_dispatch.rs`; `src/frontend/components/UI/UninstallModal/index.tsx` (whole);
    `src/frontend/screens/Library/components/GameCard/__tests__/uninstallFromCard.test.tsx` as the pattern of a jsdom test with real components.
  </read_first>
  <behavior>
    Write these first and see them fail.

    The scan, over temp homes:
    - a bottle seeded with every "normal" entry of the table, the game's manifest and folder: nothing found, complete;
    - a modded copy in `steamapps/common`: its path; the same in the other `Program Files` root; a loose archive in `common`: its path;
    - a game folder in `drive_c/Games`, one directly in `drive_c`, one in `Program Files`: their paths; empty folders: nothing;
    - `users/x/Documents/Foo/bin/foo.exe`: `drive_c/users/x/Documents/Foo`; a `My Games` folder without an `.exe`: nothing;
    - no bottle and no `drive_c`: nothing found, complete; the bottle or `drive_c` is a link: not complete;
    - a folder without read permission (skip the test for root): not complete, and what was found elsewhere is still listed;
    - a link in `common` and in `drive_c` that points out of the bottle: not followed (a marker behind it is never found), not reported;
    - each limit hit (entries, results, time; a test passes its own limits): not complete, never empty-and-complete;
    - the manifest missing: no own folder, everything in `common` is listed, complete; the manifest unreadable, without `installdir`, or with one
      that is not one plain folder (`..`, `A/B`): everything in `common` is listed, not complete;
    - case and Unicode form of a normal name or of the own folder do not matter; control and bidi characters in a name are replaced;
    - the comparison rule of the context, each arm.

    The op, over a temp home: contents equal to the shown report call the engine once; fewer than shown too; one more folder than shown answers
    `steambridge_uninstall:contents-changed`, with no engine call and no observation; a complete, empty bottle goes without a shown report.

    The shell: the route reply holds `bridgeBottle` with name and report for a bridge install and `null` otherwise; a failed query on macOS with a
    numeric id answers the derived name with `{ found: [], complete: false }`, off macOS and for any other name `null`; the uninstall decoder takes a
    good sixth argument and refuses an unknown member, a wrong type, and a report over its bounds.

    The box: with findings it lists each path as text (a name with HTML tags in it shows literally); with an incomplete, rejected or malformed
    reply on macOS it shows the "couldn't check" line; for a bridge game the saves line shows; for a native game and off macOS none of this; Yes sends
    the report that was shown as the sixth argument, and only five arguments when there is no bridge bottle.
  </behavior>
  <action>
    **The scan.** New module `bridge_contents` in `gamelib-steaminstall`, beside `bridge_facts`, which already says "nothing here spawns or writes" and is
    used by both crates that need this. `scan_bridge_bottle(home, app_id) -> BottleContents` over an inner function that takes the limits. Follow the
    table in the context and put it in the module doc. Limits: 20 000 directory entries read, 50 results, 2 seconds, 3 levels in the `.exe`
    search. Read a folder's entries (counted against the limit), sort them, then visit. Use the entry's own type, so no link is followed; also
    check the bottle folder and `drive_c` without following. A folder that vanished during the scan is no error; any other read error makes the
    report incomplete, and the scan goes on elsewhere. Never enter the game's own folder. The bottle's name comes from `bridge_bottle_name_for`, the
    manifest from `bottle_steamapps_dir` through `gamelib_steamfiles::acf::read_acf`; the installdir becomes one folder name through
    `top_level_segment` of `gamelib-steampoll` (make it `pub`), and is only ever compared with names that were listed, never joined to a path.
    Lossy UTF-8, control and bidi characters replaced by U+FFFD, a path over 1024 UTF-16 units cut and the report incomplete. The scan logs nothing.

    `BottleContents` derives serde in both directions (camelCase, unknown members refused) and equality, has a hand-written `Debug` that prints the
    number of results and `complete` only (T-28-04), `within_bounds()`, and the comparison rule as one method.

    **The query.** No new channel. The reply of `getSteamDeleteRoute` gains `bridgeBottle: { name, contents } | null`, filled when
    `find_bridge_install_bottle` answers a bottle, because that is exactly when the uninstall takes the bridge route. Every closed reply says the
    fail-closed value of the behaviour list; pass the platform in, so both arms are tested.

    **The delete.** `window.api.uninstall` gets an optional sixth argument `bridgeBottle?: { contents: BridgeBottleContents }`. Decode it strictly in
    `uninstall_channel_request`; absent or `null` is "no report shown". It goes through `UninstallRequest` and `BridgeRequest` as an opaque value
    (`gamelib-app` takes no Steam crate) with a redacted `Debug`, and reaches `steambridge_uninstall` as the required member `bottle`, which the
    shell fills with an empty, complete report when none was shown. Add the member to `SteambridgeUninstallArgs` in `inprocess_args.rs` too: it
    decodes first and would drop it. In `uninstall.rs` scan again right before the engine call and refuse per the rule. In `steam.rs` the new
    rejection word becomes the notice kind `uninstall-refused-bottle-contents` and `RunEnd::Stopped`, as the busy word does. Every other place that
    builds an `UninstallRequest` says that no report was shown. The recordings stay as they are: `golden_uninstall.rs` adds the member when it
    builds the op's arguments.

    **The renderer.** `bridgeBottle.ts`: `parseBottleContents(value: unknown)`, all or nothing, with the same bounds. `steamUninstallConfirm.ts`:
    `readSteamDeleteRoute(appName)`, the one reader of the channel, used by `uninstallNeedsConfirm` and by the modal; a rejection or a reply without a
    readable `bridgeBottle` is, on `window.platform === 'darwin'` and for a numeric name, the bottle name derived from the app id with an incomplete
    report, else `null`. `BridgeBottleChoice` renders, from the report only: the list (plain text children, `overflow-wrap: anywhere`, a maximum
    height with its own scroll, never through a translation parameter), the incomplete line, and the existing saves warning. The modal shows it for a
    bridge game that is not a DLC, and passes the report it showed to `uninstall`. The colours follow `uninstallModal__riskWarning`: amber, theme tokens only.

    **Texts**, English only, in the `gamelib` namespace with literal keys: `uninstall.bottleHoldsMore` "The bottle {{bottle}} holds more than the
    game:"; `uninstall.bottleNotChecked` "GameLib couldn't check everything in the bottle {{bottle}}. It may hold more than the game.";
    `steam.uninstall.refusedBottleContents` "{{game}} was not uninstalled. Its bottle holds something that was not in the list you confirmed. Uninstall
    the game again to see the list." The new notice kind goes into the type in `steam.ts`, `REQUEST_KINDS` and the text switch.

    **Generators.** `pnpm gen:ipc-contract` after `native.ts` and `nativeChannels.json` (argument, returns, good and bad vectors). `pnpm i18n`, then
    `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib`. Add the two new frontend files (`bridgeBottle.ts`,
    `BridgeBottleChoice/index.tsx`) to `files` in `i18nGateScope.json` and `i18nForkTouchedFiles.json`, in order and by hand, with a clause at the end
    of the first one's `generatedBy`, and move the pinned counts in `genI18nGateScope.test.ts` by two (387 and 512 today) with a dated comment. Do not
    run the scope generator. Commit.
  </action>
  <verify>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-steaminstall --lib -- bridge_ 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-steambridge --lib --test golden_uninstall --test maintenance_log_hygiene --test golden_coverage 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-app --lib --test golden_uninstall 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-shell --bin gamelib-shell -- uninstall_native move_native steamlaunch_dispatch steambridge_dispatch inprocess_args 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/actions/__tests__/bridgeBottle.test.ts src/frontend/screens/Game/GamePage/actions/__tests__/steamUninstallConfirm.test.ts src/frontend/components/UI/UninstallModal/__tests__/bridgeBottle.test.tsx src/frontend/components/UI/UninstallModal/__tests__/bottleToggle.test.tsx src/frontend/screens/Library/components/GameCard/__tests__/uninstallFromCard.test.tsx src/frontend/state/__tests__/SteamRequestNotice.test.ts src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <automated>set -o pipefail; pnpm -s check:ipc-contract 2>&1 | tail -5 && npx jest --selectProjects Meta --runTestsByPath meta/__tests__/genIpcContract.test.ts meta/__tests__/nativeChannelOwnership.test.ts meta/__tests__/rendererAllowList.test.ts meta/__tests__/ipcDomainCensus.test.ts meta/__tests__/lintTranslations.test.ts meta/__tests__/genI18nGateScope.test.ts meta/__tests__/hardcodedStringGate.test.ts meta/__tests__/safetyWireParity.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -30</automated>
    <automated>set -o pipefail; pnpm -s lint-translations:gamelib 2>&1 | tail -2 && pnpm -s i18n-churn-guard 2>&1 | tail -3</automated>
    <automated>grep -rl 'fn scan_bridge_bottle' src-tauri/src src-tauri/crates | wc -l # [HEAD=0 EXPECT==1 @9a9155e150]</automated>
    <automated>git diff --exit-code --stat "$(git merge-base HEAD main)" -- src-tauri/crates/gamelib-steambridge/tests/fixtures src-tauri/crates/gamelib-app/tests/fixtures</automated>
    <automated>set -o pipefail; pnpm -s codecheck 2>&1 | tail -20 && node meta/jestMockCeiling.cjs | tail -3 && pnpm -s lint 2>&1 | tail -10 && pnpm -s find-deadcode 2>&1 | tail -10</automated>
    <automated>npx prettier --check src/common/types/steam.ts src/common/types/ipc/native.ts src/common/types/ipc/nativeChannels.json src/frontend/screens/Game/GamePage/actions/bridgeBottle.ts src/frontend/screens/Game/GamePage/actions/steamUninstallConfirm.ts src/frontend/screens/Game/GamePage/actions/__tests__/bridgeBottle.test.ts src/frontend/screens/Game/GamePage/actions/__tests__/steamUninstallConfirm.test.ts src/frontend/components/UI/BridgeBottleChoice/index.tsx src/frontend/components/UI/BridgeBottleChoice/index.scss src/frontend/components/UI/UninstallModal/index.tsx src/frontend/components/UI/UninstallModal/__tests__/bridgeBottle.test.tsx src/frontend/components/UI/UninstallModal/__tests__/bottleToggle.test.tsx src/frontend/state/SteamRequestNotice.ts src/frontend/state/__tests__/SteamRequestNotice.test.ts src/frontend/components/UI/SteamEngineLaunchNotice/index.tsx src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/SteamEngineLaunchNotice.test.tsx meta/i18nCatalogPresenceBaseline.json meta/i18nGateScope.json meta/i18nForkTouchedFiles.json meta/__tests__/genI18nGateScope.test.ts</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo clippy -p gamelib-steaminstall -p gamelib-steampoll -p gamelib-steambridge -p gamelib-app -p gamelib-shell --all-targets -- -D warnings 2>&1 | tail -20 && cargo fmt -p gamelib-steaminstall -p gamelib-steampoll -p gamelib-steambridge -p gamelib-app -p gamelib-shell -- --check)</automated>
    <fails_when>non-zero exit, a named test target or filter that runs 0 tests, a FAIL line, a stale contract, a changed recording under `tests/fixtures`, a hard failure of lint-translations, a count that misses its EXPECT, or a file named by prettier or cargo fmt</fails_when>
  </verify>
  <done>
    For a bridge game the box names what else is in the bottle, or says that it could not check, and says that saves go. The bottle is deleted
    only when it holds nothing the box did not show; otherwise nothing is removed and the notice says why. A normal bottle shows only the saves
    line. `public/locales/` and `ipcSchemaSnapshot.json` are ignored by prettier, so no formatter check
    covers them: `lint-translations` and `check:ipc-contract` are their checks. Committed.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The user can keep the bottle, and a reinstall never deletes a kept one</name>
  <files>src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs, src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs, src-tauri/crates/gamelib-steambridge/src/install/flow.rs, src-tauri/crates/gamelib-steambridge/src/ops.rs, src-tauri/crates/gamelib-steambridge/tests/golden_uninstall.rs, src-tauri/crates/gamelib-steambridge/tests/golden_install_flow.rs, src-tauri/crates/gamelib-steambridge/tests/maintenance_log_hygiene.rs, src-tauri/crates/gamelib-steambridge/tests/install_log_hygiene.rs, src-tauri/crates/gamelib-app/src/uninstall/steam.rs, src-tauri/crates/gamelib-app/tests/golden_uninstall.rs, src-tauri/src/uninstall_native.rs, src-tauri/src/steambridge_dispatch.rs, src-tauri/src/ipc_contract.rs, src/common/types/ipc/native.ts, src/common/types/ipc/nativeChannels.json, src/common/types/ipc/ipcSchemaSnapshot.json, src/frontend/screens/Game/GamePage/actions/bridgeBottle.ts, src/frontend/screens/Game/GamePage/actions/__tests__/bridgeBottle.test.ts, src/frontend/components/UI/BridgeBottleChoice/index.tsx, src/frontend/components/UI/UninstallModal/index.tsx, src/frontend/components/UI/UninstallModal/__tests__/bridgeBottle.test.tsx, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <read_first>
    `remove_copy`, `refuse_unsafe_copy`, `copy_args` and `root_resolved` in `src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs`;
    `remove_copy` and its refusals in `src-tauri/crates/gamelib-steampoll/src/acf_copies.rs`; `installs_open` in
    `src-tauri/crates/gamelib-steambridge/src/session/ops.rs`; `ceg_dead_end`, `win64_no_shim` and `remove_bridge_bottle` in
    `src-tauri/crates/gamelib-steambridge/src/install/flow.rs`.
  </read_first>
  <behavior>
    - keep: `steampoll_acf_remove_copy` runs for the bridge source, the engine's bottle removal never does, the observation runs with source
      `bridge`, and the answer is `removed`; an absent manifest answers `absent` and still observes;
    - keep does not scan, so contents that changed do not refuse it: nothing but the game goes;
    - keep while the game is open, and while GameLib cannot tell, removes nothing and answers its own word for each; a manifest that is
      downloading or unreadable, a refusal by the safety check or by the remover: nothing observed, one word;
    - the words become the existing notices `uninstall-refused-running`, `uninstall-check-failed` and `uninstall-refused-unverified`;
    - a dead end (CEG, and win64 without a shim) over a temp home: a clean bottle goes as today; a bottle with another folder stays, and only the
      game's folder and manifest go; an incomplete scan keeps the bottle too; a refused game removal is logged with a word and the dead end carries on;
    - the box: the toggle is on (delete) for a clean, complete report and off (keep) for findings or an incomplete one; on shows the saves
      warning, off shows the "stays" line; Yes sends `keep` as chosen, with the report.
  </behavior>
  <action>
    **Wire.** The object of Task 1 gains the required member `keep: boolean`, in the renderer's argument, in `nativeChannels.json` and in the op's
    `bottle`. Without a sixth argument it is `false`. Run `pnpm gen:ipc-contract`.

    **Removing only the game.** One function in `remove_all.rs` that takes the contexts, the app id, the removal facts and the poll roots: it reads the
    bridge manifest's state, and for an installed one builds the arguments of the sweep with this one entry and no bottle, and calls the existing
    `remove_copy`. So the path-changed test, the safety check, the shared-folder rule and the remover's own guards all apply, and no second
    deleter exists. Any state but installed or absent is a refusal.

    **The uninstall op.** With `keep`, on the same flight: ask whether the game is open, then remove only the game, then observe as today. The open check
    is `installs_open` for the game's folder; hand it to `uninstall_op_with` as a function, because it reads process-wide state and a test
    needs its own. The delete path does not need it: the engine stops the wineserver there.

    **The dead ends.** `remove_bridge_bottle` in `flow.rs` scans first. Clean and complete: as today. Otherwise the bottle stays and only the game
    goes, through the function above with the bottle's own `steamapps` as the bridge root. The install context has no safety port, so take
    `maintenance::current()` at the call and pass it in as an option; without one the game stays too. Log fixed words and the app id only. The
    recorded dead ends have no bottle on disk, so they scan clean and must pass unchanged.

    **The box.** `BridgeBottleChoice` gets the toggle, with the existing key `uninstall.removeBottle` and the bottle's name, `value` and `onChange`.
    `bridgeBottle.ts` says what is preselected, in one function that both boxes use. New text `uninstall.bottleStays` "The bottle and everything else in
    it stay. You can delete the bottle in CrossOver." While the toggle is off the saves warning is not shown, because saves stay. Run `pnpm i18n` and
    rewrite the presence baseline as in Task 1. Commit.
  </action>
  <verify>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-steambridge --lib --test golden_uninstall --test golden_install_flow --test golden_remove_all_copies --test maintenance_log_hygiene --test install_log_hygiene --test golden_coverage 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-app --lib --test golden_uninstall 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-shell --bin gamelib-shell -- uninstall_native steambridge_dispatch inprocess_args 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/actions/__tests__/bridgeBottle.test.ts src/frontend/components/UI/UninstallModal/__tests__/bridgeBottle.test.tsx src/frontend/components/UI/UninstallModal/__tests__/bottleToggle.test.tsx 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -30</automated>
    <automated>set -o pipefail; pnpm -s check:ipc-contract 2>&1 | tail -5 && pnpm -s lint-translations:gamelib 2>&1 | tail -2 && pnpm -s i18n-churn-guard 2>&1 | tail -3 && pnpm -s codecheck 2>&1 | tail -20 && pnpm -s lint 2>&1 | tail -10</automated>
    <automated>git diff --exit-code --stat "$(git merge-base HEAD main)" -- src-tauri/crates/gamelib-steambridge/tests/fixtures</automated>
    <automated>npx prettier --check src/common/types/ipc/native.ts src/common/types/ipc/nativeChannels.json src/frontend/screens/Game/GamePage/actions/bridgeBottle.ts src/frontend/screens/Game/GamePage/actions/__tests__/bridgeBottle.test.ts src/frontend/components/UI/BridgeBottleChoice/index.tsx src/frontend/components/UI/UninstallModal/index.tsx src/frontend/components/UI/UninstallModal/__tests__/bridgeBottle.test.tsx meta/i18nCatalogPresenceBaseline.json</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo clippy -p gamelib-steambridge -p gamelib-app -p gamelib-shell --all-targets -- -D warnings 2>&1 | tail -20 && cargo fmt -p gamelib-steambridge -p gamelib-app -p gamelib-shell -- --check)</automated>
    <fails_when>non-zero exit, a named test target or filter that runs 0 tests, a FAIL line, a stale contract, a changed recording, or a file named by prettier or cargo fmt</fails_when>
  </verify>
  <done>
    With the toggle off, Uninstall removes the game's folder and manifest, leaves the bottle and everything else in it, and the title reads
    uninstalled. A reinstall that ends in a dead end keeps a bottle that holds anything else. Every refusal deletes nothing and has a notice.
    Committed.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: "Remove all Steam installs" uses the same check and the same choice, and the todo is closed</name>
  <files>src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs, src-tauri/crates/gamelib-steamlaunch/tests/golden_install_route.rs, src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs, src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs, src-tauri/crates/gamelib-steambridge/src/ops.rs, src-tauri/crates/gamelib-steambridge/tests/golden_remove_all_copies.rs, src-tauri/crates/gamelib-steambridge/tests/maintenance_log_hygiene.rs, src-tauri/src/steam_bridge_native.rs, src-tauri/src/steambridge_dispatch.rs, src-tauri/src/steamlaunch_dispatch.rs, src-tauri/src/ipc_contract.rs, src/common/types/steam.ts, src/common/types/ipc/native.ts, src/common/types/ipc/nativeChannels.json, src/common/types/ipc/ipcSchemaSnapshot.json, src/frontend/screens/Game/GamePage/actions/steamInstalls.ts, src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts, src/frontend/screens/Game/GamePage/actions/__tests__/steamInstalls.test.ts, src/frontend/screens/Game/GamePage/components/InstallTab/SteamInstallsConfirm.tsx, src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx, src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts, .planning/todos/completed/2026-12-30-uninstall-deletes-a-bridge-bottle-holding-other-files.md</files>
  <read_first>
    `SteamInstall` and `steam_install` in `src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs`; `remove_all`, `remove_all_channel` and
    `confirmed_installs` in `src-tauri/src/steam_bridge_native.rs`; `ListedCopy`, `within_bounds` and `remove_copy` in `remove_all.rs`; `listed_copies` in
    `src-tauri/crates/gamelib-steambridge/tests/golden_remove_all_copies.rs`; `src/frontend/screens/Game/GamePage/actions/steamInstalls.ts`,
    `useUninstallActions.ts` and `SteamInstallsConfirm.tsx` (whole).
  </read_first>
  <behavior>
    - the list: a bridge install whose bottle goes carries that bottle's report; every other install carries `null`;
    - the comparison in the shell: a bridge entry whose bottle now holds more than was shown is refused and not sent to the sweep; one that holds less
      is removed; with the bottle kept, a changed report does not matter; every other member is still compared for equality;
    - the sweep op: a bottle that holds more than its listed report is refused before any file goes; one that changes while the game's files go stays,
      and the answer says `bottleLeft` as today; an entry without a report never removes a bottle;
    - keep: the game's bridge files go, the bottle stays, the entry counts as removed, no `bottleLeft` notice;
    - the box: findings, the incomplete line and the toggle under the bridge entry only; Yes sends the list it showed and the choice; one entry whose
      report is malformed makes the whole list unreadable, so no button.
  </behavior>
  <action>
    **The list.** `SteamInstall` and `SteamInstallCopy` gain `bottle_contents` / `bottleContents`: the report exactly when `bottle` is set, else `null`. The hand-written
    `Debug` says only whether it is there. `confirmed_installs` refuses a report over its bounds, or one without a bottle.

    **The sweep.** `steamRemoveAllCopies(appName, copies, keepBottle: boolean)`, the third argument required. In `remove_all` compare every member but the
    report for equality, and the report with the rule of Task 1, unless the bottle is kept. In the sweep op's list entry the flag that says "the bottle goes
    too" becomes the listed report itself, or `null` for "the bottle stays": then nobody can ask for a bottle without saying what it was shown to
    hold. Scan before the game's files are removed, and again right before the engine call; the manifest is gone by then, which the scan
    reads as "no own folder", so an unchanged bottle still matches. Task 2's keep path passes `null`. The golden test derives the report of its bridge
    entries as empty and complete; the recordings and `deltas.json` stay as they are. Update the decoders in the two dispatch files and
    their vectors, and run `pnpm gen:ipc-contract`.

    **The box.** `steamInstalls.ts` reads the member with `parseBottleContents`. `SteamInstallsConfirm` holds the choice in its own state, preselected
    by the shared function, renders `BridgeBottleChoice` under the bridge entry that has a bottle, and reports each change to a callback;
    `confirmRemoveAll` starts from the same preselection and sends the last value. The existing line about the whole bottle shows only while the
    toggle is on, and stands in for the saves warning there, so that the box says it once.

    **The todo.** Move it with `git mv` to `.planning/todos/completed/` and end it with a `## Progress` section in the form its neighbours use: the date, the
    quick id, the commits, what is fixed, and that the live checks are owed.

    **SUMMARY.** Record as owed, not run: (1) open the uninstall box for several real bridge games, note anything normal that is listed, then close it with No;
    (2) in a throwaway bridge game with an extra folder in `steamapps/common`, uninstall with the bottle kept, look that the folder is still
    there, reinstall; (3) add a folder while the box is open, press Yes, look for the notice and that nothing went; (4) the same box in "Remove all Steam
    installs". Record as limits: what is not looked into (the context), the few seconds of T-cdj-12, and that GameLib has no button that deletes
    a kept bottle later. Commit.
  </action>
  <verify>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-steamlaunch --lib --test golden_install_route 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-steambridge --lib --test golden_uninstall --test golden_remove_all_copies --test golden_install_flow --test golden_orchestrate_install --test golden_orchestrate_maintenance --test golden_update --test golden_verify --test golden_coverage --test maintenance_log_hygiene --test install_log_hygiene --test shutdown_install --test gate_tags 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -30)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-shell --bin gamelib-shell 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/actions/__tests__/steamInstalls.test.ts src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/uninstallCancelKeepsSteamShortcut.test.tsx src/frontend/components/UI/UninstallModal/__tests__/bridgeBottle.test.tsx 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <automated>set -o pipefail; pnpm -s check:ipc-contract 2>&1 | tail -5 && npx jest --selectProjects Meta 2>&1 | grep -E '^FAIL |^Tests:|●' | tail -30</automated>
    <automated>set -o pipefail; pnpm -s lint-translations:gamelib 2>&1 | tail -2 && pnpm -s i18n-churn-guard 2>&1 | tail -3 && pnpm -s codecheck 2>&1 | tail -20 && node meta/jestMockCeiling.cjs | tail -3 && pnpm -s lint 2>&1 | tail -10 && pnpm -s find-deadcode 2>&1 | tail -10 && pnpm -s planning-gates 2>&1 | tail -5</automated>
    <automated>git diff --exit-code --stat "$(git merge-base HEAD main)" -- src-tauri/crates/gamelib-steambridge/tests/fixtures src-tauri/crates/gamelib-steamlaunch/tests/fixtures</automated>
    <automated>test ! -e .planning/todos/pending/2026-12-30-uninstall-deletes-a-bridge-bottle-holding-other-files.md && grep -c '261231-cdj' .planning/todos/completed/2026-12-30-uninstall-deletes-a-bridge-bottle-holding-other-files.md</automated>
    <automated>npx prettier --check src/common/types/steam.ts src/common/types/ipc/native.ts src/common/types/ipc/nativeChannels.json src/frontend/screens/Game/GamePage/actions/steamInstalls.ts src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts src/frontend/screens/Game/GamePage/actions/__tests__/steamInstalls.test.ts src/frontend/screens/Game/GamePage/components/InstallTab/SteamInstallsConfirm.tsx src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo clippy -p gamelib-steaminstall -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app -p gamelib-shell --all-targets -- -D warnings 2>&1 | tail -20 && cargo fmt -p gamelib-steaminstall -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app -p gamelib-shell -- --check)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo clippy -p gamelib-steaminstall -p gamelib-steamlaunch -p gamelib-steambridge -p gamelib-app --all-targets --target x86_64-pc-windows-gnu -- -D warnings 2>&1 | tail -20)</automated>
    <fails_when>non-zero exit, a named test target that runs 0 tests, a FAIL line, a stale contract, a changed recording, a todo that is in both folders or in neither, or a file named by prettier or cargo fmt</fails_when>
  </verify>
  <done>
    Both boxes show the same findings, offer the same choice and refuse the same change. No path deletes a bridge bottle without the scan.
    The todo is in `completed/` (`.planning` is ignored by prettier: match its neighbours by hand). The owed live checks and the limits are in the
    SUMMARY. Committed.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer → shell | the shown report and the keep choice arrive over IPC; both are untrusted |
| bottle → scan | names, links, permissions and the manifest in the bottle are written by games, mods and the user |
| disk now → disk later | another program can change the bottle between the box, the last scan and the deletion |
| scan → screen and log | found names are shown to the user and must not reach a log |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-cdj-01 | Tampering | `uninstall` and `steamRemoveAllCopies` arguments | critical | mitigate | A path from the renderer is never used to read or delete. The report is only compared with the shell's own scan; the bottle is derived from the app id. Strict decode, bounded count and length |
| T-cdj-02 | Tampering | content that appeared after the box opened | high | mitigate | Scan again right before the engine call, in the uninstall, the sweep and both dead ends; more than was shown refuses |
| T-cdj-03 | Tampering | links out of the bottle | high | mitigate | Entry types are read without following; the bottle folder or `drive_c` being a link makes the report incomplete; a test plants a marker behind a link |
| T-cdj-04 | Tampering | path traversal through the manifest's `installdir` | high | mitigate | Reduced by `top_level_segment` and only compared with listed names, never joined; anything but one plain folder makes the report incomplete |
| T-cdj-05 | Repudiation | a failed check that reads as "nothing found" | high | mitigate | Unreadable folder, a limit, a failed or malformed reply: all incomplete, all warn, and all preselect "keep" |
| T-cdj-06 | Denial of service | a huge or deep bottle | medium | mitigate | 20 000 entries, 50 results, 3 levels, 2 s; the query runs on a plain thread and starts no process |
| T-cdj-07 | Denial of service | keep deletes files under a running game | high | mitigate | `installs_open` before anything goes; open or "cannot tell" refuses |
| T-cdj-08 | Tampering | keep deletes the wrong folder | high | mitigate | Only through the sweep's `remove_copy`: path-changed test, safety check, the remover's own guards |
| T-cdj-09 | Tampering | an install dead end deletes a kept bottle | high | mitigate | Both dead ends scan first and delete the bottle only when it scans complete and empty |
| T-cdj-10 | Information disclosure | found names in logs | medium | mitigate | The scan logs nothing; the types' `Debug` is redacted; log lines hold the op, the app id and fixed words; the hygiene tests plant a marker as a folder name |
| T-cdj-11 | Spoofing | a folder name that imitates the box's text or holds markup | low | mitigate | Plain text children, never a translation parameter; control and bidi characters replaced; bounded length |
| T-cdj-12 | Tampering | the seconds in which the engine stops the wineserver and deletes | medium | accept | The engine cannot depend on the Steam crates; the window is the one every bottle removal has, and it opens only after a clean comparison |
| T-cdj-SC | Tampering | npm/pip/cargo installs | high | mitigate | This plan adds no package |
</threat_model>

<verification>
- The commands of the three tasks pass; after Task 3 the whole `gamelib-shell` test binary and the whole Meta project pass.
- Never run the whole `gamelib-steambridge` test suite here: `real_crossover` and `helper_real` read this Mac's own CrossOver and profile. The named
  targets are enough.
- `git diff --name-only "$(git merge-base HEAD main)"` names only files of this plan.
- No recorded case changed.
- Every caller of `REMOVE_BRIDGE_OP` in `src-tauri/crates/gamelib-steambridge/src` scans right before it: `grep -rn 'REMOVE_BRIDGE_OP' src-tauri/crates/gamelib-steambridge/src`
  names three call sites (uninstall, sweep, dead ends), and the SUMMARY names the scan of each.
</verification>

<success_criteria>
- Before a bridge bottle is deleted the user has seen the name of everything the scan found in it, or was told that it could not be checked.
- The user can keep the bottle, and what is kept survives the uninstall and a later reinstall.
- A bottle that changed since the box, or that cannot be read, is never deleted on the strength of "nothing found".
- "Remove all Steam installs" behaves the same, through the same scan.
</success_criteria>

<output>
Create `.planning/quick/261231-cdj-warn-before-uninstall-deletes-a-bridge-b/261231-cdj-SUMMARY.md` when done, with the owed live checks and the limits of Task 3.
</output>
