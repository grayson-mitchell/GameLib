# Phase 98: Shell cutover - Research

**Researched:** 2026-12-17
**Domain:** Removing the Node sidecar from a Tauri v2 app: renderer IPC cutover to the Rust native router, links, single-instance, quit, boot, dev-vault compile-out
**Confidence:** HIGH for the inventory and seams (read from source this session); MEDIUM for plan-count estimates

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Quit
- **D-01 (download prompt stays, text becomes true):** Quitting while a download is running still asks
  first, but the sentence says the download resumes on the next start (Phase 93 made that true), for
  example "A download is in progress. It will pick up where it left off next time." The current
  `gamelib:box.quit.download` text ("Quitting GameLib stops it") is replaced.
- **D-02 (running game: two choices, as today):** With a game running, the dialog offers stay, or quit and
  end the game. The named / several / unnamed sentences from `quitHandler.ts` carry over. No "quit, keep
  playing" button and no hide-until-the-game-exits behaviour.
- **D-03 (one quit path):** The app menu, window close (when exit-to-tray does not apply), tray Quit and
  Ctrl+Q all go through the same Rust quit path. Bridge hosting asks with its existing text. The
  fail-closed reads stay: a failed game-running or hosting read asks, `cancelId` is the safe "No", and a
  dismissal is "No".

#### Links
- **D-04 (launch links only):** No new link type. SC1's "opens the right screen" means today's outcomes: an
  installed game launches, and an uninstalled one gets the "Install it?" prompt leading to the install
  dialog, both warm and cold start. There is no `gamelib://game` or other navigation link.
- **D-05 (unknown game is visible):** A link to a game that is not in the library brings GameLib forward
  with a message along the lines of "Couldn't find that game in your library". Today it only logs. A
  `--no-gui` (Steam shortcut) launch shows the message too and exits when it is dismissed.
- **D-06 (link-supplied args and altExe kept, with the confirm):** Same rules as `protocol.ts` today: `altExe`
  must resolve inside the game's install folder, `-`-prefixed args are dropped for gog, the dialog shows
  the exact executable and arguments with unsafe characters escaped, and the default, Escape and dismissal
  answer is "Don't launch". Declining means no launch at all. A Steam title never receives them.
- **D-07 (the rest of link behaviour is unchanged):** `gui=false`, `hideWindowOnProtocolLaunch` applying to
  cold-start links only, loading installed state before a cold-start lookup, and the `--no-gui` auto-exit
  when a launch ends with no game session (but not while an in-app dialog is on screen) all carry over.

#### Features only the sidecar serves
- **D-08 (these four are ported):** The startup release check and changelog modal, the user-selectable
  login background artwork, the Linux Snap warning, and the Reset GameLib action are ported to Rust as
  they work today. None is dropped.
- **D-09 (drop rule for anything else):** Port by default. If some other minor feature proves
  disproportionately hard to port, the planner may drop it without asking first, and lists every such
  drop in the plan and in the phase summary. This does not reach the four in D-08, anything in the
  success criteria, or core flows (sign-in, library, install, launch, settings).
- **D-10 (dead surface is deleted):** Electron-only leftovers with no behaviour (for example
  `getWebviewPreloadPath`, which returns `''`) are deleted, not ported, as are the SC4 leftovers.

#### Live gate
- **D-11 (one gate at the end, Mac by hand):** One operator live gate on the final tree, after the last
  sub-phase. Sub-phases close on tests and CI, with no early smoke. The operator tests on the Mac only,
  on `pnpm tauri:dev` plus one local packaged build. Windows and Linux link, single-instance and quit
  paths are covered by CI, and their live checks are added to the existing Phase 99 Windows/Linux live
  checks.
- **D-12 (upgrade check moves to Phase 99):** Check 4 of the Phase 93 live-checks todo ("the finished list
  survives an upgrade", which needs two signed builds) is not run at the 98 gate. It joins Phase 99's
  signed update-from-previous-release test. Checks 1, 2, 3, 5, 6 and the todo's "Also check" items stay at
  the 98 gate. A plan in this phase re-homes check 4 in the todo so it is not lost.

#### Carried forward (locked in earlier phases; not re-asked)
- **Measure, then split** (96 D-01, 97 D-01): the first planner pass sizes the phase. Over about 15 plans,
  the planner proposes a 98 family (98, 98.1, ...) in strict sequence sharing this CONTEXT.md, and the
  operator approves the split before execution. Retired schedule rows are dated by the sub-phase that
  deletes them.
- **Deletion discipline** (97 D-03): a raw importer pass and a row census before each deletion plan; rows
  follow their last caller.
- **Record, then port, then delete**, with goldens recorded from the real TS before each port. Rust never
  calls TS (95 D-03).
- **The bridge install and maintenance drivers are deleted here** (96.4 D-964-01, 97 D-03), with the
  download hand-off (93-14).
- **`processShortcut` (ctrl+q/k/j/l) goes with the quit path in this phase** (94 D-27).
- Standing rules: fix quirks during the port; no back-compat or migration code (no users yet).

#### Folded Todos
- `.planning/todos/pending/2026-12-17-phase-93-download-queue-live-checks.md`: the Rust download queue's live
  checks, parked for this gate (minus check 4, see D-12). It also carries code this phase inherits: delete
  `downloads_handoff.rs`, `downloadHandOff.ts`, both hand-off frames, the `downloads_run_settled` op and the
  `BridgeHandOff` port; keep serving the queue's 32-bit reinstall offer (`gogMacArchVerdict`) from whatever
  replaces its sidecar listener; retire the 14 channels it lists from both sides.
- `.planning/todos/pending/2026-12-17-retire-fifteen-orphaned-sidecar-to-rust-channels.md`: 15 sidecar-to-Rust
  channels with no TS caller since 92.3. Delete the wire; keep the in-process function where a Rust caller
  uses it.
- `.planning/todos/pending/2026-12-17-retire-the-dead-sidecar-presence-hooks.md`: presence hooks no runner
  defines; every Play and game exit still round-trips to the sidecar to be answered `false`.

### Claude's Discretion
- Crate and module layout for the Rust router, link handler, quit path and boot sequence, and the order in
  which registrations are cut over.
- How the dev vault is cfg-gated out of release builds. Rust already gates it at runtime (env var plus
  `tauri::is_dev()`); SC3 needs it absent from the release binary, and the TS `devSecretVault` currently
  owns creating the 0600 file.
- What replaces `processGuards` and the dead-sidecar dialog (panic and boot-failure handling in a
  single-process app).
- How `processShortcut`'s four hotkeys are served (renderer-side or a Rust command), behaviour unchanged.
- Exact wording of the D-01 and D-05 strings, through the existing i18n catalogues.

### Deferred Ideas (OUT OF SCOPE)
- A `gamelib://game` link that opens a game's page without launching it. Offered and declined for this phase
  (D-04).

(Also out of scope per CONTEXT.md `<domain>`: Phase 99's deletion of `src/backend`, the SEA build, the backend jest
project and the sidecar CI steps; packaged builds without Node; the update-from-previous-release test; Phase 101;
new link types.)
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| RET-01 | `gamelib://` links, single-instance handling and quit work with no sidecar | Channel census (105 channels), Rust-to-sidecar census, boot step map, quit path and link path sections, sequencing constraints, pitfalls 1-6 |
| RET-04 | Dev builds do not prompt for the Keychain on every launch (`devSecretVault` ported, cfg-gated out of release builds) | Dev-vault section: the vault is already implemented in Rust including 0600 file creation; the work is a `#[cfg(dev)]` compile-out plus deleting the TS twin |
</phase_requirements>

## Summary

The phase title understates the work by roughly 4x. The renderer's allow-list has 237 channels; 132 are already
answered by the Rust native router and **105 are still answered by the sidecar**. Of those 105: 5 are dead, 25 are thin
re-points to work Rust already does, 38 have a Rust op but TypeScript still assembles the arguments or guards the call,
and 37 have their actual behaviour in TypeScript. On top of the renderer channels there is a Rust-to-sidecar surface
(deep links, tray launch, quit, window focus, launch hooks, one-way frames) and several Rust boot actions that only fire
when the sidecar prints its READY line.

Non-test `src/backend/` is 61k raw lines but **29.2k lines of code** once comments and blank lines are stripped
(excluding `testUtils`). About 10-12k of those describe behaviour that needs a Rust equivalent or a Rust orchestrator;
the rest (RPC, store mirrors, library mirrors, reply parsers, log forwarder, host shims, bootstrap wiring) is deleted
without a port. The largest single surprises are the Steam bridge install/maintenance orchestration (still TS, reached
from the Rust download queue through the hand-off), Steam Move/Verify/Stop, uninstall orchestration, and settings
read/write.

The estimate is **about 72 plans (range 60-78)**, well over the ~15-plan threshold. The proposed split is six strictly
sequential sub-phases, 98 to 98.5, strangler style: channels move to the native router while the sidecar still runs, and
the sidecar stops being spawned only in the last sub-phase.

**Primary recommendation:** Cut over channel family by channel family through the existing
`nativeChannels.json` -> `gen:ipc-contract` -> `native_router.rs` seam, keep the sidecar running until 98.5, move links,
quit and boot in 98.4 (after the reads they depend on are native), and make "stop spawning the sidecar" its own late
plan preceded by a test that the non-native channel set is empty.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Renderer IPC dispatch for the 105 channels | Rust shell (native router) | preload (unchanged names) | The router already owns 132 channels with exclusive ownership |
| Link parsing, validation, confirm, launch decision | Rust (pure logic in a crate, wiring in shell) | Renderer (install dialog via `installGame` push) | Untrusted input; must never be decided in the renderer |
| Single-instance + focus | Rust shell (`single_instance.rs`) | - | Already Rust; only the forward target changes |
| Quit decision, dialog, teardown | Rust shell | Renderer (Ctrl+Q and Console-mode button only send `quit`) | Exit budget and registrants live in Rust |
| Ctrl+K/J/L navigation | Renderer | - | The TS handler only pushes `openScreen`; no backend state is involved |
| Settings read/write | Rust (store host owns the files already) | Renderer (forms) | Files are already written by Rust from TS store frames |
| Game info / library reads | Rust (domain crates hold the libraries) | - | TS holds only mirrors of Rust state |
| Connectivity monitor | Rust shell | Renderer (listens to `connectivity-changed`) | Timer + HTTP probes; signin already consumes the status in Rust |
| Secrets + dev vault | Rust shell (`*_secrets.rs`) | - | Already Rust |
| Panic / boot-failure handling | Rust shell | - | Single process after cutover |

## Census 1: the 105 renderer channels the sidecar still answers

Method: `RENDERER_CHANNELS` minus `NATIVE_INVOKE_CHANNELS` and `NATIVE_SEND_CHANNELS`, computed from
`src-tauri/src/ipc_contract.rs:1240,1486,1605` (237 - 115 - 17 = 105), then each handler body read in the
comment-stripped registration files. [VERIFIED: codebase, read this session]

### A. Dead: delete, do not port (5)

| Channel | Why |
|---------|-----|
| `getWebviewPreloadPath` | Returns `''` (`appShellFlowRegistration.ts`); D-10 names it |
| `setTitleBarOverlay` | Body is a logged no-op; delete the channel and its renderer call |
| `devSweepEpicCookieDomain` | Dev-only, not in preload; SC4 names `devEpicCookieSweep` |
| `getCometVersion` | Preload export exists, **no frontend caller** found; re-grep before deleting |
| `getShellPath` | Preload export exists, **no frontend caller** found; re-grep before deleting |

### B. Rust already does the work: re-point (25)

| Group | Channels | Existing Rust |
|-------|----------|---------------|
| Store embed (10) | `storeEmbedOpen/Hide/Show/Close/TakeNavEvents/Back/Forward/Reload/Navigate/SetBounds` | `RUST_STORE_EMBED_*` ops, `store_embed.rs`; the TS adds reply coercion and a finite-bounds check |
| Clipboard (2) | `clipboardReadText`, `clipboardWriteText` | `clipboard.rs` |
| macOS App Management (2) | `getAppManagementStatus`, `openAppManagementSettings` | existing status op; the settings URL is already on the exact-URL allow-list in `relay_commands.rs:233` |
| Open-URL (5) | `openLoginPage`, `openKofiPage`, `openWinePrefixFAQ`, `openSidInfoPage`, `openWebviewPage` | opener + `shell_open.rs` (shares `openPolicyCases.json` fixture with the TS policy) |
| Shell services (5) | `notify`, `openDialog`, `lock`, `unlock`, `relaunchApp` | `notification_show.rs`, `dialogs.rs`, `wake_lock.rs`, `app_lifecycle.rs`. `lock`/`unlock` keep two held ids; `relaunchApp` must go through the exit path |
| Trivial (1) | `getMaxCpus` | `std::thread::available_parallelism` |

### C. Rust op exists; TS still assembles facts or guards the call (38)

| Group | Channels | What has to move |
|-------|----------|------------------|
| Engine / Wine (10) | `getEngineState`, `callTool`, `runWineCommand`, `runWineCommandForGame`, `winetricksApply`, `winetricksAvailable`, `winetricksInstalled`, `toggleDXVK`, `toggleDXVKNVAPI`, `toggleVKD3D` | `engineWineResolvers.ts` (290 code lines) + `services/gameCommandFacts.ts`, `services/winetricksTarget.ts` (~200): settings + game facts assembly |
| Shortcuts (6) | `shortcutsExists`, `addShortcut`, `removeShortcut`, `addToSteam`, `removeFromSteam`, `isAddedToSteam` | `shortcutsResolvers.ts` (88) + `humbleshortcuts/shortcuts.ts` (240): fact gathering; also called from router uninstall/import paths |
| Game ops (9) | `getExtraInfo`, `getInstallInfo`, `getLaunchOptions`, `isGameAvailable`, `isNative`, `kill`, `repair`, `changeInstallPath`, `changeGameVersionPinnedStatus` | per-runner router games call Rust ops; TS adds status/progress pushes (`repair`), stop + wineserver shutdown (`kill`), the "Default" launch option, existence checks |
| Runner misc (4) | `getLegendaryVersion`, `syncSaves`, `getAchievements`, `getPlaytimeFromRunner` | online / Epic-status gates, `disablePlaytimeSync` check |
| Launch family (5) | `launch`, `refreshLibrary`, `steamDirectLaunchVerdict`, `steamLaunchWithoutSteamOnce`, `steamPlayHere` | `launch` = steam handed-to-client branch (minimize-on-launch) else `RUST_LAUNCH_RUN`; `refreshLibrary` = per-runner fan-out + auth-trigger note + Humble ownership recompute |
| Steam misc (3) | `getSteamInstallSize`, `setSteamBridgeUserRoute`, `steamRemoveAllCopies` | manager glue incl. `sweepInstallCopies.ts`, `safeSteamRemove.ts` (destructive: keep the safety guard) |
| Abort (1) | `abort` | TS `AbortRegistry` forwards to Rust `runner_abort`; make the Rust registry the only one |

### D. Behaviour lives in TypeScript: real port (37)

| Group | Channels | TS source of truth |
|-------|----------|--------------------|
| Settings (9) | `requestAppSettings`, `requestGameSettings`, `getGameSettings`, `setSetting`, `writeConfig`, `changeLanguage`, `changeTrayColor`, `showUpdateSetting`, `hasExecutable` | `config.ts` (234), `game_config.ts` (268), `settingsFlowRegistration.ts` (129), `gameSettingWrite.ts`, `settingsMirrorResync.ts`, `appshell/language.ts`. The read side is already largely in Rust: `gamelib-engine/src/config.rs:376` (`global_settings_merged`), `:473` (`game_settings`) |
| Game info (2) | `getGameInfo`, `setGameMetadataOverride` | `gamedetails/dispatch.ts`, `gamedetails/overrides.ts`, `info/gameOverrides.ts`, `miscRuntime` (`metadataChanged` push). Read from Rust library state per runner |
| Install flows (4) | `uninstall`, `moveInstall`, `importGame`, `checkGameUpdates` | `utils/uninstaller.ts` (382), `safety/*` (274), `installFlowRegistration.ts` (233), `utils/checkGameUpdates.ts`, `storeManagers/index.ts` auto-update (184) |
| Cache / reset (3) | `clearCache`, `clearAchievementCache`, `resetHeroic` | `utils.ts` subset. `resetHeroic` = guarded delete of GamesConfig + config.json, drop cached docs, relaunch after 1 s (D-08) |
| Files (5) | `checkDiskSpace`, `pathExists`, `openFolder`, `showItemInFolder`, `showConfigFileInFolder` | `rendererPathGuard.ts`, `openPolicy.ts`, `knownFolders.ts`, `utils/filesystem` |
| Compatibility marks (3) | `getRunsForMeMap`, `setRunsForMe`, `getCrossoverIndex` | `runsForMe/*` (109), `info/crossover.ts`; emits `runsForMeChanged` |
| D-08 app shell (3) | `getLatestReleases`, `getCurrentChangelog`, `getLoginBackground` | `appshell/releases.ts`, `appshell/themes.ts`, `utils.ts`. **`getLatestReleases()` returns `[]` unconditionally today**; "port as it works today" is a constant. Changelog reads `public/changelog.json`; login background is a data: URL with an extension-to-MIME allow-list |
| Lifecycle (4) | `frontendReady`, `quit`, `processShortcut`, `dialogDisplayed` | `appShellFlowRegistration.ts`, `quitHandler.ts`, `dialog/*`. `frontendReady` carries: protocol ready flag, readopted-games announce, Snap warning (D-08), `detectVCRedist`, read-only-stores notice, `--no-gui` early return |
| Connectivity (3) | `get-connectivity-status`, `set-connectivity-online`, `connectivity-changed` | `online_monitor.ts` (258) + `connectivityNow.ts`: state machine, 4 probe URLs, retry countdown, 15 s offline watch, `{status, retryIn, epoch, seq}` push |
| OAuth (1) | `oauthCaptureLogin` | `oauthLoginCapture.ts` (206) over Rust `login_window.rs` primitives (GOG / Epic / Amazon code capture) |

## Census 2: what Rust asks of, or pushes to, the sidecar

[VERIFIED: codebase, `src-tauri/src/{main,sidecar,tray,terminate_veto,launch_dispatch,engine_dispatch,store_dispatch}.rs` read this session]

| Surface | Where | Classification |
|---------|-------|----------------|
| `handleProtocolUrl` invoke | `main.rs:1326` (unix accept loop), `main.rs:2473` (OS deep link), `single_instance/windows_pipe.rs` | Port (98.4 links) |
| `launch` + `trayResolveRunner` invokes | `tray.rs:298,321` | Re-point to the native launch handler and a native runner lookup |
| `health` probe + `quit` send | `terminate_veto.rs:58-95` (`quit_via_sidecar`) | Replace with the Rust quit path |
| `shellWindowFocused` send | `main.rs:1648` -> Steam `refreshInstallState` | Re-point to the Rust Steam install-state reconcile |
| `launchManagerCall` hooks | `launch_dispatch.rs:153` | `set_presence`, `clear_presence`: dead (folded todo). `launch_facts`, `launch`, `sync_saves`: steam-only arms, likely unreachable, prove first. `game_title`, `force_uninstall`, `persist_bottle_wine_version`, `update_gog_playtime`, `wine_settings_write`: need native implementations |
| Library mirror frames (Steam, Epic, GOG, Amazon) | `*_dispatch.rs` sinks via `engine_dispatch::send_frame_to_sidecar` | Delete with the TS mirrors |
| macArch verdict frames (Steam, GOG, Epic) | same | **Port**: they trigger the 32-bit "reinstall the Windows version" prompt (`macArch/recovery.ts`, 252). The GOG one also serves the download queue (folded todo) |
| `steamCredentialsMissingChanged` | `signin_dispatch` / `steamsvc_dispatch` | **Port**: the TS listener is what writes/deletes `credentialsMissing` in the Steam config store |
| `steamSignInChanged` | same | Delete with the TS lease client once the bridge drivers are Rust |
| `runnerOutput` / `runnerSpawned` | launch crate sink | Delete with the TS process runner |
| `downloadsBridgeRun` / `downloadsBridgeCancel` + `downloads_run_settled` | `downloads_handoff.rs` (898 lines) | Delete after the Rust bridge driver exists (98.3) |
| Humble / engine / gog UI frames through `send_to_sidecar` | `humble_dispatch.rs:131`, `engine_dispatch.rs:182`, `gog_dispatch.rs:272,912` | Audit each channel name for a TS listener with a side effect before deleting the sink |
| Store mirror events | `store_dispatch.rs:760-771` | Delete at the end (needed by TS readers until then) |
| `rustInvoke` dispatch arms, log frames, store frames, `openExternal` frame, `frontendMessage` relay | `sidecar.rs:428+`, `rust_dispatch.rs` | Delete in 98.5 |

### TS-originated renderer events that need a Rust emitter

From a scan of `sendFrontendMessage` / `pushFrontendMessage` literals in non-test backend code:
`gameSettingWriteFailed`, `gameStatusUpdate` (Rust already emits), `installGame`, `metadataChanged`, `openScreen`
(becomes renderer-local), `progressUpdate`, `pushGameToLibrary`, `refreshLibrary`, `removalRefusedNotice`,
`runsForMeChanged`, `showDialog` (Rust already emits in 6 modules), `steamBridgeSetupRequired`, `steamRequestNotice`,
plus `connectivity-changed`. Every plan that deletes a TS emitter must name its Rust replacement.

## Census 3: TS still required at runtime, and sizing

Code lines below are non-comment, non-blank, non-test lines measured this session (29,219 total; `testUtils` excluded).

| Area (dir) | Code lines | Of which needs a Rust equivalent (est.) | Notes |
|------------|-----------|----------------------------------------|-------|
| `storeManagers/steam/` | 8,380 | ~2,500 | Bridge drivers 819 + bottle lifecycle/tools ~640 + lease client 150; `moveNative` 315; `runningFromFolder` 287; `stopSteamLaunchedGame` 192; `gameMaintenance` 69; macArch glue. Mirrors, shims and reply parsers die |
| `sidecar/` | 6,589 | ~2,200 | bootstrap 1,430 is mostly wiring (~300 behaviour); `sidecarRpc` 542 dies |
| root files | 3,362 | ~2,100 | utils 1,021 (partly dead), protocol 343, game_config 268, online_monitor 258, config 234, quitHandler 202 |
| `utils/` | 1,364 | ~800 | uninstaller 382, macArch 201, checkGameUpdates, filesystem |
| `stores/` + `store/` | 1,248 | 0 | TS mirror of files Rust already owns |
| `logger/` | 927 | ~30 | only the boot "System facts" line; `gamelib-log` owns logging |
| `process/` + `host/` | 1,283 | 0 | TS runner and host seams |
| `enginewine/` + `services/` | 1,110 | ~500 | fact assembly; check `enginewine/twin.ts` against the Rust decision |
| `storeManagers/{gog,legendary,nile,sideload}/` + index | 2,058 | ~600 | router shims over Rust ops; `isNative`, `isGameAvailable`, auto-update, shortcut cleanup after uninstall, redist queueing after GOG import |
| `launchrust/` | 539 | ~200 | hooks + known-fix twins |
| `gamedetails/`, `dialog/`, `appshell/`, `safety/`, `macArch/` | 1,187 | ~900 | |
| `humbleshortcuts/`, `runsForMe/`, `info/`, `login/`, `*rust/` shims, `downloads/`, misc | ~1,170 | ~450 | |
| **Total** | **29,219** | **~10,800** | |

### Plan estimate

| Work area | Est. plans |
|-----------|-----------|
| 1. Pass-throughs (census A+B), connectivity monitor, in-app dialog service, path guards + file channels | 6 |
| 2. Game info, overrides, game-ops channels, presence-hooks todo | 6 |
| 3. Settings read and write, language, tray icon | 6 |
| 4. Engine/Wine facts, shortcuts, runner misc, compatibility marks | 6 |
| 5. Launch channel, tray launch, launch hooks, refreshLibrary, focus refresh | 5 |
| 6. Uninstall, move, import, update check + auto-update, cache clear, Reset | 7 |
| 7. Bridge install/maintenance orchestrator in Rust; delete hand-off + drivers | 7 |
| 8. Steam Move/Verify/Stop, remove-all-copies, size/route, macArch recovery prompts | 6 |
| 9. OAuth capture, remaining D-08 items, `frontendReady` | 5 |
| 10. Links + single-instance rewire + D-05 | 3 |
| 11. Quit path + D-01 + Ctrl shortcuts | 3 |
| 12. Boot re-home (READY-gated work, boot jobs, sign-in activation) | 3 |
| 13. Dev-vault compile-out; panic and boot-failure handling | 2 |
| 14. Stop spawning; delete wire, orphaned channels, `sidecar/`, unreachable TS, gates; entry stub | 6 |
| 15. Live gate, D-12 todo re-home, Phase 99 Windows/Linux checklist additions | 1 |
| **Total** | **~72** (range 60-78) |

### Proposed split (strict sequence, shared CONTEXT.md)

| Sub-phase | Scope (work areas) | Est. plans | Closes when |
|-----------|-------------------|-----------|-------------|
| **98** Native reads and services | 1, 2 | 12 | Store embed, clipboard, files, connectivity, dialogs service, game info and game-ops channels are native; presence hooks retired |
| **98.1** Settings, engine and shortcuts | 3, 4 | 12 | Settings read/write and all fact-assembling Wine/shortcut channels are native |
| **98.2** Launch and install flows | 5, 6 | 12 | Play (library and tray), refresh, uninstall/move/import/update-check, cache clear and Reset are native |
| **98.3** Steam remainder | 7, 8 | 13 | Bridge drivers and hand-off deleted; Steam Move/Verify/Stop and macArch prompts served by Rust |
| **98.4** Links, quit, boot | 9, 10, 11, 12 | 14 | Non-native renderer channel set is empty; links, quit and boot work with the sidecar state absent (proved by test) |
| **98.5** Cutover and deletion | 13, 14, 15 | 9 | No sidecar spawn; SC3; SC4 deletions; D-11 live gate passed |

Why these boundaries: each later sub-phase consumes reads the earlier one made native (quit needs `game_title`; links
need game lookup + settings read + native launch; boot deletion needs every TS boot-time consumer gone). 98.3 is the
one with the most genuinely new Rust orchestration and is isolated so its risk does not hold up the rest.

## Standard Stack

No new dependencies. Everything this phase needs is already in the workspace. [VERIFIED: `src-tauri/Cargo.toml`, `src-tauri/crates/` listing]

| Need | Use | Where it already is |
|------|-----|---------------------|
| Renderer channel registration | `src/common/types/ipc/nativeChannels.json` + `pnpm gen:ipc-contract` + `native_router.rs` | 132 channels already use it |
| Blocking/crate work off the async runtime | `native_router::on_plain_thread` | `native_router.rs:137` |
| Exit work | `gamelib_core::shutdown` + `handle_exit` drains | `main.rs:990-1142` |
| Child processes | `gamelib-proc` | convention |
| Settings read (merged with factory defaults) | `gamelib-engine` `config::global_settings_merged`, `config::game_settings` | `crates/gamelib-engine/src/config.rs:376,473` |
| Settings / store file writes | `gamelib-store` `StoreHost` docs (`settings/global`, `GamesConfig/<app>`) | `crates/gamelib-store/src/host.rs` |
| Translations in Rust | `gamelib-i18n` `Catalog::t(key, default, params)` | `crates/gamelib-i18n/src/lib.rs:142` |
| Native message box with buttons / dismissal semantics | `dialogs.rs` `rpc_dialog_message` internals (extract to a callable fn) | `dialogs.rs:228+` |
| Guarded recursive delete | `gamelib-safety` | used by TS today through `safety/rustSafety.ts` |
| Deep links | `tauri-plugin-deep-link` 2 (already registered) | `main.rs` |
| URL parsing | the `url` crate (already pulled in by Tauri; declare it on the crate that uses it) | |

**Installation:** none.

## Package Legitimacy Audit

Not applicable: this phase installs no external packages. If a plan finds it needs one, it must run the legitimacy gate first.

## Architecture Patterns

### System architecture (end state)

```text
 OS: gamelib:// URL / argv / Apple event          second launch
          |                                            |
          v                                            v
 [deep-link plugin | argv read]              [unix socket | named pipe]
          \                                            /
           v                                          v
              [link queue: validate (deep_link_decision)]
                          |
                          v
              [link planner (pure): parse -> lookup -> decide]
                 |unknown        |not installed       |installed
                 v               v                    v
           D-05 message     "Install it?"      args/altExe? -> confirm (default No)
           raise (+exit if  yes -> raise +           |
           --no-gui)        installGame push         v
                            (held until        native launch handler -> launch funnel
                             frontendReady)

 Renderer --tauri invoke--> sidecar_invoke (name unchanged)
                              -> allow-list verdict -> NativeRouter (ALL channels)
                                     -> *_dispatch / domain crates -> store host, gamelib-proc
                              <- FRONTEND_MESSAGE_EVENT {channel,args}

 menu Quit | red X | tray Quit | Ctrl+Q | dock Quit
          \      |        |         |        /
           v     v        v         v       v
        [quit path: single-flight -> read state (fail closed) -> ask -> mark_quitting
                    -> kill tracked games -> abort runs -> app.exit(0)]
                                     |
                                     v
                 RunEvent::Exit -> handle_exit -> run_exit(5 s budget, drains)
```

### Recommended layout (discretion)

- Pure, unit-testable logic in a new crate `src-tauri/crates/gamelib-app/`: link parse + decision, quit decision + message
  composition, online-monitor state machine, settings merge/write rules. **A new crate must be added to the explicit `-p`
  list in `.github/workflows/rust-test.yml` (line ~149) or CI never runs its tests.**
- Shell wiring as `src-tauri/src/{links_native,quit,boot,app_shell_native,connectivity_native}.rs`, following the
  existing `*_native.rs` / `*_dispatch.rs` naming.
- Do not grow `main.rs` (5,505 lines); move `run_setup`'s sidecar-gated parts into `boot.rs`.

### Pattern 1: One channel family per plan, strangler style
1. Record goldens from the real TS handler (oracle-harness pattern under `src/backend/testUtils/*Oracle`).
2. Implement the Rust handler; add the channel to `nativeChannels.json` (with `valid`/`invalid` vectors); run `pnpm gen:ipc-contract`.
3. Router ownership is exclusive: the moment the channel is in the manifest the sidecar is never asked. There is no flag and no fallback.
4. Delete the TS handler, its tests, its schedule rows; lower count floors with a dated comment.
5. `pnpm check:ipc-contract`, scoped `cargo test`, scoped jest.

### Pattern 2: Fail-closed native confirms
Quit: buttons `[No, Yes]`, dismissal = No. Link confirm: buttons `[Don't launch, Launch]`, default 0, dismissal = 0.
A dialog transport error must map to index 0. Encode the answer as an enum (`Stay`/`Quit`, `Decline`/`Launch`), not an index.

### Pattern 3: Hold renderer-bound pushes until `frontendReady`
Today a cold-start link waits on sidecar boot and a native dialog, which hides a race. In Rust the handler can finish
before React has mounted its listeners. Queue `installGame` (and any D-05 in-app surface) until `frontendReady` has been seen.

### Anti-patterns to avoid
- **Deleting the sidecar spawn and porting what breaks.** Several Rust paths degrade silently when `SidecarState` is absent (see Pitfall 1).
- **Porting TS shims.** Most router classes and `*rust/` modules only marshal a `requestRustInvoke`; call the Rust function directly.
- **New Rust-to-TS calls to bridge a gap.** "Rust never calls TS" (95 D-03); reorder the plans instead.
- **A second exit wait.** Add a drain or hold a registrant; never a new timeout on the exit path.

## Boot: what the TS does today and where each step goes

`BOOT_STEP_NAMES` from `bootstrap.ts` (45 steps), grouped. [VERIFIED: codebase]

| TS step(s) | Behaviour | End state |
|-----------|-----------|-----------|
| `app-folder` | Renames a legacy `heroic` config folder | **Delete** (no back-compat rule). Confirm Rust creates the app folder on a clean profile |
| `outbound-http-tracking`, `logger`, `sidecar-rpc`, `host-services`, `shell-exe-receipt`, `rpc-server`, `ready-sentinel` | Sidecar plumbing | Delete |
| `stores`, `config`, `secret-vault`, `secret-stores` | Store mirrors, config instances, vault file | Delete. Rust does `store_boot::open_all` and owns the vault. `config` also runs a `configStore.settings` resync and factory-default write on a fresh profile: port with area 3 |
| `steam-session-state`, `steam-bottle`, `steam-user`, `*-runtime`, `store-managers`, `*-library-mirror`, `abort-registry`, `app-runtime`, `misc-runtime`, `command-runner`, `humble-services`, `info-caches` | Construct TS state and mirrors | Delete as their consumers go |
| `boot-facts` | One "System facts" log line | Port, trivial |
| `asset-root-check` | Logs whether `public/` and runner binaries exist | Port as a bounded log-only check or drop under D-09 |
| `i18n` | Loads catalogues for backend strings | Rust `gamelib-i18n`; needed before any Rust dialog. Known: queue notifications keep the boot language until relaunch |
| `app-shell-state`, `register-handlers` | Handler registration, initial tray icon sync | Router registration; initial tray-icon sync moves with area 3 |
| `protocol-url-handler`, `startup-protocol-url` | Registers the link handler; handles an argv link **after** READY | Rust reads argv / `deep_link().get_current()` after `run_setup` has installed every dispatcher |
| `online-monitor-owner`, `online-monitor` | Starts probing; pushes status into the engine; status also reaches `signin_dispatch` by sniffing the outgoing frame (`sidecar.rs:537`) | Rust monitor; must call `signin_dispatch::observe_connectivity` and the engine online setter directly |
| `anticheat-listener`, `releases-fetch` | Non-Windows: fetch `release-data.json` when online, then `anticheat_status` / `anticheat_download` | Rust boot job, bounded, registrant-held |
| `legacy-zoom-cleanup` | One-shot cleanup | **Delete** (SC4) |
| `store-user-reconcile` | When online: if Epic reports signed out, delete `userInfo` from config store | Port into the Rust online-gated boot jobs |
| `rosetta` | macOS: after i18n, dialog if Rosetta is missing | Port |
| `gog-presence` | On `disableGOGPresence` setting change, call the GOG presence op | Port as a side effect of the Rust settings writer |

**Rust work that today only runs on the READY line** (`sidecar.rs:444-460`) and must get a new trigger in boot:
`on_sidecar_ready_steamlib`, `legendary_dispatch::on_sidecar_ready_legendary` (also releases held frames),
`gog_dispatch::on_sidecar_ready_gog` (also releases **held hand-offs**, which include 32-bit reinstall offers),
`nile_dispatch::on_sidecar_ready_nile`, `downloads_handoff::on_sidecar_ready_downloads`, `signin_dispatch::activate()`
(**starts the sign-in pass**; without it no store is probed at boot).

**Ordering constraints**
1. Single-instance decision, then logger, then reaper, then `tauri::Builder` (pinned by Rust source tests in `main.rs:2978-3056`; keep).
2. Stores open before any dispatcher install (already so).
3. All dispatchers installed and the router managed before the link queue starts draining.
4. i18n catalogue before any dialog-producing boot job.
5. Every boot job bounded and registrant-held (Rust shutdown contract).
6. Initial connectivity status known (or defaulted) before `signin_dispatch::activate()`; it reads `last_online()`, which defaults to `true`.

## Quit path

Today: close handler / macOS app-menu item + terminate veto / tray Quit -> `quit_via_sidecar` -> health probe -> `quit`
frame -> TS `flushStores(2 s)` -> `quitHandler.handleExit()` -> `app_exit` -> `RunEvent::Exit` -> `handle_exit`.
If the probe fails, Rust calls `app_handle.exit(0)` **without asking**. [VERIFIED: `terminate_veto.rs:58-95`]

`handleExit` order to preserve (`src/backend/quitHandler.ts:202-310`):

1. Read bridge hosting (failure or anything but `false` counts as hosting), queue running (failure counts as running), game running (failure counts as running, and uses the unnamed sentence).
2. If any is true: ask with `[No, Yes]`, `cancelId: 0`. "No" returns with nothing changed.
3. On Yes: `markQuitting` on the queue **first** (`quitHandler.ts:265`), then kill tracked games (`:286`), then abort in-flight runs (`:295`). A failure in any step logs and the quit continues.
4. Release Steam session (`:300`) and exit. In Rust this is already the `steamcm` drain in `handle_exit`.

Rust port notes:
- `isLocked` checks `GamesConfig/lock` (`bootstrap.ts`). No writer of that file was found in TS or Rust; drop it.
- `handle_exit` already calls `downloads_dispatch::mark_quitting()` (`main.rs:1000`), but games are killed before `app.exit`, so the quit path must call it itself before the kill.
- Make the path single-flight: a second Cmd+Q or red-X while the dialog is open must not open a second dialog.
- Never show the dialog with `blocking_show` on the main thread (tauri-plugin-dialog 2.7.2 `lib.rs:355-356`: "should *NOT* be used when running on the main thread context"). Run on a worker, as `quit_via_sidecar` does today.
- Keep `macos_terminate_veto` (dock Quit / Cmd+Q must be cancelled so the dialog can be asked; a power-off is never blocked) and `mark_exiting` on `ExitRequested` with a code.
- `relaunchApp` and Reset relaunch without asking today; keep that, but route them through the normal exit so drains run.
- D-01 changes `gamelib:box.quit.download` in the catalogues. `i18next-parser.config.js:45` has `keepRemoved: true`, so keys used only from Rust survive `pnpm i18n`; new keys must be added to the catalogues by hand.
- Ctrl shortcuts (discretion): serve renderer-side in `src/frontend/helpers/shortcuts.ts`: `q` -> `window.api.quit()`, `k` -> `/settings/general`, `j` -> `/download-manager`, `l` -> `/library`. Deletes the `processShortcut` channel and the `openScreen` round trip.

## Links and single-instance

Already Rust: URL validation (`deep_link_decision`, `protocol_url_arg`), unix socket + Windows mutex/pipe, the focus
sentinel for a plain second launch, scheme registration, `--no-gui` window hiding. Only the forward target and the whole
of `protocol.ts` (343 code lines) move.

Behaviour checklist from `protocol.ts` (goldens should cover each):
- Two URL forms: path form `gamelib://launch/<runner>/<appName>` (no args or altExe) and query form `?appName=&runner=&arg=&altExe=`; `gamelib://ping` only logs; other hosts are ignored.
- Runner validated against `legendary|gog|nile|sideload|steam`; with no runner, search in that order.
- Cold start = frontend not ready yet **or** process uptime < 15 s (`protocol.ts:54,75`). In Rust use an `Instant` taken at process start. Cold start loads installed state from disk first (gog and legendary only).
- Hide the window when `gui=false|0|no`, or cold start and `hideWindowOnProtocolLaunch === true` (factory default is `true`).
- Installed, non-Steam: gog drops `-` args, altExe must be contained in `install_path` (refuse otherwise), then confirm if any args or altExe remain. Steam goes to the client launch and never sees either.
- Not installed: Yes/No with `cancelId: 1`; Yes raises the window if hidden or `--no-gui`, then pushes `installGame(appName, runner)`.
- `--no-gui`: exit after the handler unless the result is launched/installing or an in-app dialog was raised during it. TS uses `inAppDialogRaiseCount`; Rust needs the same counter on its `showDialog` emitter(s), which exist in several modules today. Route them through one function.
- D-05 is new: unknown game -> raise window + message; `--no-gui` exits after dismissal. Also cover "no appName in URL" deliberately.

Platform entry points: macOS delivers cold and warm links as Apple events through `on_open_url`; Windows/Linux cold links
arrive in argv (today forwarded to the sidecar's argv as `forward_args`) and warm links through the pipe/socket. Removing
the sidecar removes the argv consumer, so Rust must read argv itself. Guard against handling the same cold link twice
(argv and `get_current()` both report it on Windows/Linux).

## Dev vault (RET-04, SC3)

- Rust already implements the whole vault, **including creating the 0600 file**: `DevVaultSecretSource::create` writes `{}` with mode `0o600`, refuses symlinks and re-asserts the mode (`info_secrets.rs`, used by `steam_secrets.rs` and `humble_secrets.rs` via `open_vault`). The TS `devSecretVault.ts` is a second creator of the same file and can simply be deleted.
- Runtime gate today, `src-tauri/src/info_secrets.rs:194-196`: `env == Some("1") && is_dev`, with `is_dev` = `tauri::is_dev()`.
- Flag: `package.json:32`: `"tauri:dev": "cross-env GAMELIB_DEV_SECRET_VAULT=1 pnpm tauri:dev:run"`.
- **Compile-out: use `#[cfg(dev)]`.** `tauri-build` 2.6.3 emits this alias for the app crate (`tauri-build-2.6.3/src/lib.rs:206-211,519`: `cfg_alias("dev", is_dev())`, with a matching `rustc-check-cfg`). It is on under `tauri dev` and plain `cargo test`, and off under any `tauri build` (including `--debug`), because the CLI enables `tauri/custom-protocol`. [VERIFIED: installed crate source]
- Scope: `DevVaultSecretSource`, `open_vault`'s vault branch, `DevVaultHumbleSecretSource`, the Steam vault source, `SourceKind::DevVault`, the log strings, the env constant. Keep the runtime env check inside the `cfg(dev)` code.
- `keyring_dispatch.rs` is the sidecar-facing keyring wire (no vault); delete it with the wire and check `main.rs` source-pin tests that name it (`main.rs:4052`).

## Replacement for processGuards and the dead-sidecar dialog (discretion)

| Failure | Today | Recommended |
|---------|-------|-------------|
| Panic on a worker / handler thread | n/a | Already contained (`catch_unwind` in the router) and recorded by `install_panic_hook` (`main.rs:840`). Release profile does not set `panic = "abort"`. Also forward the panic record's first line to `gamelib.log` |
| Panic on the main thread | n/a | Process dies; panic hook has written the record; the reaper reclaims helpers. No new code |
| Boot failure in `run_setup` | Spawn failure shows a blocking native error with the log path, then `exit(1)` (`main.rs:1150-1180`) | Move that exact dialog to wrap `run_setup` / `.build()` failure, replacing the bare `.expect(...)` |
| Backend died mid-session | Dead-sidecar dialog: Restart / Quit (`sidecar.rs:757`) | Delete. There is no second process to die |
| Unhandled promise rejection / stdio EPIPE | `processGuards.ts` | Delete. Check that shell logging never uses a panicking `println!` on a closed stdout (use `shell_eprintln!`) |

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Recursive deletes (uninstall, Reset, remove-all-copies) | `std::fs::remove_dir_all` with a path check | `gamelib-safety` guarded removal | Protected roots, known-install overlap and trust roots are already encoded |
| Path containment (altExe, `GamesConfig/<app>`, renderer paths) | string prefix checks | the existing contained-path helpers + `shell_open.rs` policy with shared fixtures | symlinks, `..`, Windows drive forms |
| Settings defaults merge | a new defaults table | `gamelib-engine` `factory_defaults` / `global_settings_merged` | parity with TS already tested |
| Killing games on quit | pid lists, `pkill` | existing tracked-kill-all op through `gamelib-proc` | pid-and-stamp proof, pgid guards |
| Exit timing | new timeouts | `handle_exit` drains | one 5 s budget |
| Dismissal semantics of native dialogs | a fresh rfd call | `dialogs.rs` message implementation | Esc once meant "Yes, kill everything" on Windows/Linux |
| Link URL validation | a new regex | `deep_link_decision` / `protocol_url_arg` | already gated and tested per platform |

## Runtime State Inventory

| Category | Items Found | Action Required |
|----------|-------------|-----------------|
| Stored data | `config.json` (`defaultSettings`), `GamesConfig/<app>.json`, electron-store-shaped JSON stores (configStore `settings`, `userInfo`, `showSnapWarning`; Steam `credentialsMissing`), `games.recent` for the tray | Code edit only: Rust writers must keep the same file shapes and keys, because the renderer and other Rust readers read them. No data migration (no users yet) |
| Live service config | None: no external service holds sidecar-specific configuration | None |
| OS-registered state | `gamelib://` scheme registration (points at the app binary, unchanged); desktop/Steam shortcuts that launch `gamelib://` with `--no-gui`; single-instance socket / mutex name (unchanged) | None. Existing shortcuts are a live-gate check, not a migration |
| Secrets/env vars | Keychain items unchanged; `GAMELIB_DEV_SECRET_VAULT` keeps its name; sidecar-only env (`GAMELIB_SIDECAR_ENTRY`, `GAMELIB_NODE`, `GAMELIB_SHELL_EXE`, `GAMELIB_APP_ROOT`, `GAMELIB_STORE_BOOT`, `GAMELIB_STEAM_ROOT_DEFAULT`) | Code edit: stop setting them. Check any Rust reader of `GAMELIB_STEAM_ROOT_DEFAULT` semantics when porting `steamRootDefault` |
| Build artifacts | `build/main/sidecar.js`, `src-tauri/binaries/gamelib-sidecar-*`, `externalBin` | Stay until Phase 99. See the boundary section: the sidecar entry needs a stub once `bootstrap.ts` is deleted |

## Boundary with Phase 99

`tauri.conf.json:55` declares `"externalBin": ["binaries/gamelib-sidecar"]`; `rust-test.yml:124` and `release-tauri.yml:357`
run `pnpm build:sidecar-sea`; `test.yml:57` runs `pnpm smoke:sidecar`; `package.json:35` puts `pnpm build:sidecar` in the dev launch.

`src/sidecar/index.ts:53-55` imports `backend/sidecar/bootstrap` and calls `init`. **Deleting `bootstrap.ts` (SC4) breaks
`build:sidecar`, the SEA build, Rust CI and `smoke:sidecar` unless something replaces the entry**, and those steps belong to 99.

Prescription: in 98.5, replace `src/sidecar/index.ts` with a dependency-free stub that writes `__GAMELIB_SIDECAR_READY__`
and exits 0 on stdin EOF. That keeps the SEA build and `smoke:sidecar` green with zero CI edits, and 99 deletes it with
`externalBin`. The shell no longer spawns it, and the spawn code (`sidecar.rs`, `shell_state.rs`) is deleted in 98.

## Gates that will fire on deletion

| Gate | What trips it | What the plan must do |
|------|---------------|----------------------|
| `src/backend/__tests__/*ShimSchedule.test.ts` (and `storeMirrorSchedule`, `steamLibPortComplete`) | **240 rows are dated `deletedBy: 98`**; deleting a file with a live row, or leaving a row for a deleted file, fails both ways | Re-date rows to the deleting sub-phase (98.1...98.5); the allowed-phase window is read from ROADMAP, so **declare the sub-phases in ROADMAP before dating rows to them** |
| `*ChannelParity.test.ts`, `longRunningChannels.test.ts`, `rustInvokeChannel.test.ts` | Removing Rust dispatch arms or `sidecarTransport.ts` constants | Retire constant, schema, `UNBOUNDED` entry and arm in the same commit |
| File-count floors (`*_FLOOR` constants; 61 files use `assertAtOrAboveFloor` or a floor) | Bulk deletion drops a walk below its floor | Lower with a dated, measured comment, as existing rows do |
| `pnpm check:ipc-contract` (+ `meta/__tests__/genIpcContract.test.ts`, `ipcSchemaSnapshot.json`, `ipc_contract.rs`) | Any channel added, moved or removed | `pnpm gen:ipc-contract` in the same plan |
| `tauriShellSource.test.ts` (6,487 lines), `quitTeardownWiring.test.ts`, `sidecarShutdownFlagSource.test.ts`, `protocol.test.ts`, `windowsDeepLinkSuppression.test.ts`, `dialogOptionForwarding.test.ts`, `shellLogCategoryOnly.test.ts`, `abandonedInvokeAttribution.test.ts`, `capabilitiesDefault.test.ts` | They read `main.rs` / `sidecar.rs` / other Rust sources as text and pin them | Each plan that edits a pinned Rust region lists the pin test in `<verify>`; move still-true invariants into Rust tests, delete the rest |
| Rust tests that `include_str!` TS | `steambridge_dispatch.rs:4276` includes `src/backend/process/appPaths.ts`; two crate `gate_tags.rs` tests read `src/backend/testUtils/*Oracle/harness.ts`; many include `src/common/types/sidecarTransport.ts` | **Deleting those TS files is a Rust compile/test failure.** Replace the include in the same commit |
| `main.rs` in-file source-pin tests | Editing `fn main`, sidecar spawn, deep-link handler, keyring probe (`main.rs:2978-3056,4052,5181`) | Update with the code |
| Frontend and preload tests | 28 test files mention the sidecar; several read Rust or sidecar sources | Include in the deletion census |
| `meta/__tests__/` | `buildSidecarSea`, `sidecarExitCheck`, `hardcodedStringGate`, `gamelibCatalogParity`, `clippyRatchet`, `rendererZodGuard`, `viteRendererConfig` among 17 that mention the sidecar | Run the Meta project on every deletion plan |
| `clippy` ratchet (shrink-only, per platform) | New dead code after removing callers, new warnings in ported code | Delete dead Rust in the plan that orphans it |
| `pnpm i18n` + `i18n-churn-guard` | New catalogue keys | Add keys by hand to catalogues; run both |
| `pnpm smoke:sidecar` | Deleted bootstrap | The entry stub above |
| `pnpm planning-gates` | Todo frontmatter when re-homing check 4 (D-12) | Keep `severity`, `platform`, `ready` exact and in order |
| `fakeHomeIsolation.test.ts` | New tests that spawn processes from `src/` or `meta/` | `createFakeHomeProfile()` |

## Common Pitfalls

### Pitfall 1: Rust paths that degrade silently when `SidecarState` is absent
**What goes wrong:** `quit_via_sidecar` with no state calls `app_handle.exit(0)` immediately, so a build with no sidecar quits mid-download with no prompt. `send_frame_to_sidecar` returns silently, so prompts that ride on frames (32-bit reinstall offers) never appear. Tray launches log and return.
**How to avoid:** Port every row of Census 2 before removing the spawn. Add a 98.4 test that drives links, quit and tray launch with no sidecar state managed.

### Pitfall 2: Boot work gated on the READY line
**What goes wrong:** With no READY, the sign-in pass never starts and GOG's held hand-offs are never released. Nothing errors.
**How to avoid:** Give each of the six READY callbacks an explicit new trigger (boot section) and a test.

### Pitfall 3: TS config caches go stale once Rust writes settings
**What goes wrong:** `GlobalConfigV0` caches `this.config` and `createGameConfigs` caches `GameConfigV0` instances with their own `config`. After `setSetting` moves to Rust but before launch/uninstall code does, TS readers serve old values, and a later TS `flush()` can **overwrite** the Rust write.
**How to avoid:** In the settings-write plan, remove the TS caches (read the mirrored document per call, invalidate on the store mirror event) or move every remaining TS settings *writer* in the same plan (`writeConfig` from import, `setSetting` from tray/language paths, `funnelHooks` `wine_settings_write` and `persist_bottle_wine_version`).

### Pitfall 4: Rows dated 101 point at TS that dies in 98
**What goes wrong:** Schedule rows date `moveNative.ts`, `gameMaintenance.ts` (Steam `repair`), `library/runningPoll.ts` and several `steamlib*` shims to Phase 101. The sidecar is gone after 98 and `src/backend` after 99, so "wait for 101" would leave Steam Move and Verify with no implementation.
**How to avoid:** 98.3 ports today's behaviour of these (as it is, no new Verify/Move semantics; 101 still owns those) and re-dates the rows to 98.3. CONTEXT.md describes Phase 101 as "the running poll" while ROADMAP's Phase 101 is "Steam Verify & Move install"; see Open Questions.

### Pitfall 5: Cold-start races that sidecar latency used to hide
**What goes wrong:** An argv link handled natively runs within milliseconds: before library state is loaded, before the router is managed, before React listens for `installGame` or `showDialog`.
**How to avoid:** Link queue starts draining at the end of `run_setup`; installed state loaded before lookup (D-07); renderer-bound pushes held until `frontendReady`.

### Pitfall 6: Mapping dialog answers by index
**What goes wrong:** Quit and link dialogs have opposite-looking safe answers across platforms and button orders; a transport failure that defaults to the last button quits or launches.
**How to avoid:** Enum answers, explicit dismissal mapping, unit tests for dismissal on each dialog.

### Pitfall 7: Deleting a TS listener that had a side effect
**What goes wrong:** Most frame listeners only feed a mirror, but some write state or prompt (`steamCredentialsMissingChanged` writes a store key; macArch verdicts prompt; `settingChanged` toggles GOG presence; `refreshLibrary` triggers Humble ownership recompute).
**How to avoid:** For every deleted `ipc.on` / `events.on`, the plan states "no side effect" or names the Rust replacement.

### Pitfall 8: Porting dead code
**What goes wrong:** Time spent porting functions nothing calls. Found so far by grep over non-test backend code: `scheduleMacArchSweep`, `createNecessaryFolders`, `StoreManagers.initAll` (and therefore the TS Steam manager's boot `init()`), `getLatestReleases` body, the `GamesConfig/lock` check.
**How to avoid:** Raw importer pass before each port plan, not only before each deletion plan.

### Pitfall 9: Tests that never run in CI
**What goes wrong:** `rust-test.yml` runs crate tests from an explicit `-p` list. A new crate's tests are invisible, and D-11 relies on CI for Windows and Linux link/quit coverage.
**How to avoid:** Add the crate to the workflow in the plan that creates it; keep platform-specific link and single-instance tests in code that the three-OS matrix compiles.

## Code Examples

### Compile-out gate for the dev vault
```rust
// `dev` is emitted by tauri-build 2.6.3 (cfg_alias("dev", is_dev())).
#[cfg(dev)]
mod dev_vault; // DevVaultSecretSource, env constant, log strings

pub(crate) fn secret_source() -> Arc<dyn SecretSource> {
    #[cfg(dev)]
    if let Some(vault) = dev_vault::open_if_requested("info") {
        return Arc::new(vault);
    }
    Arc::new(KeyringSecretSource)
}
```

### Quit decision as a pure function (unit-testable on all three OS legs)
```rust
// Behaviour source: src/backend/quitHandler.ts:202-310
pub enum Read { Yes, No, Failed }
pub enum QuitStep { ExitNow, Ask { game: bool, download: bool, bridge: bool } }

pub fn decide(bridge: Read, queue: Read, game: Read) -> QuitStep {
    let on = |r: &Read| !matches!(r, Read::No); // a failed read counts as "yes"
    let (b, q, g) = (on(&bridge), on(&queue), on(&game));
    if b || q || g { QuitStep::Ask { game: g, download: q, bridge: b } } else { QuitStep::ExitNow }
}
```

## State of the Art

| Old approach | Current approach | Impact |
|--------------|------------------|--------|
| Renderer -> Tauri -> Node sidecar -> (rustInvoke) -> Rust | Renderer -> Tauri native router -> Rust crate | 132 channels already moved (Phases 83-97); this phase moves the last 105 |
| Exit by sidecar stdin EOF + `quit` frame | Rust quit path + `run_exit` drains | The sidecar exit convention stops applying to app behaviour after 98; CLAUDE.md text is replaced in 99 |
| Runtime-only dev-vault gate | `#[cfg(dev)]` compile-out + runtime env check | SC3 |

## Project Constraints (from CLAUDE.md)

- Stack is React + TypeScript on a Rust/Tauri shell. Do not raise deviation from upstream Heroic as a concern.
- Linux, macOS and Windows must all remain supported.
- Start file-changing work through a GSD command (`/gsd-execute-phase` for this phase).
- Rust: spawn through `gamelib-proc`; hold a `gamelib_core::shutdown::global()` Registrant for in-flight work; exit work fits `ExitBudget::DEFAULT` (5 s); bound boot work; never `PR_SET_PDEATHSIG`; never a hand-rolled kill.
- While sidecar code still exists (98 to 98.4): `unref()` new handles and leave no unbounded in-flight work at boot.
- Child processes spawned from `src/` or `meta/` use `createFakeHomeProfile()`.
- Every task `<verify>` runs `npx prettier --check` scoped to the exact paths written (never `.`); check `--file-info` first and omit with a note if all paths are ignored (Rust files are not prettier's).
- New todos in `.planning/todos/pending/` carry `severity:`, `platform:`, `ready:` in that order.
- UAT items: `### N.` at column 0, inline `expected:`, `result:` opening with a status word.
- Executor dispatch: name only the specific SUMMARY files a plan depends on; carry-forward obligations are written into the receiving PLAN.md; test/build/lint output is filtered to failures plus summary.
- After modifying code run `graphify update .`. Use `gsd-graph` for `.planning/` questions.
- Dev launch is `pnpm tauri:dev`; `tauri dev` does not rebuild the sidecar.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | Plan counts and the "needs a Rust equivalent" line estimates (~10,800 lines, ~72 plans) are judgement calibrated on file sizes and the shape of earlier phases, not measured | Census 3 | Sub-phase sizes shift; the split boundaries should still hold |
| A2 | `launch_facts`, `launch`, `sync_saves` hook arms are unreachable | Census 2 | A live Steam path loses a hook. The folded todo requires proving it first |
| A3 | Frames sent through `humble_dispatch` / `engine_dispatch` / `gog_dispatch` `send_to_sidecar` other than those named here have no side-effecting TS listener | Census 2 | A silent feature loss. Audit per channel name in the deleting plan |
| A4 | `tauri build --debug` also has `cfg(dev)` off (follows from the CLI enabling `custom-protocol`; not built this session) | Dev vault | The local packaged gate build would contain the vault. The `grep -a` check on the built binary catches it |
| A5 | On Windows/Linux a cold-start link is visible both in argv and through `get_current()` | Links | Double-handling guard is unneeded, or argv handling is needed alone. Harmless either way |

## Open Questions (RESOLVED)

1. **Phase 101's scope is described two ways.** RESOLVED (2026-12-18): CONTEXT.md D-13, operator-approved in the 98 to
   98.5 split: 98.3 ports Steam Move and Verify as they are today, adds no new polling behaviour, and Phase 101 keeps any
   new Verify/Move semantics.
   - Known: ROADMAP line 2967 is "Phase 101: Steam Verify & Move install". CONTEXT.md lists "Phase 101: the running poll" as out of scope. Schedule rows date both the Move/Verify TS and `library/runningPoll.ts` to 101.
   - Unclear: whether "the running poll" refers to something beyond the existing Rust `steampoll_read_running_app_id` op.
   - Recommendation: 98.3 ports today's Steam Move/Verify behaviour and whatever its callers need from the running-app-id read (already a Rust op); add no new polling behaviour. Raise it with the operator in the split proposal; it does not block planning.

2. **D-08 "startup release check" is a no-op today.** RESOLVED (2026-12-18): owned by 98.4, ported as it works today
   (the channel answers `[]`, honouring `checkForUpdatesOnStartup`); 98-13's ledger lists `getLatestReleases` with owner
   98.4, and that sub-phase's summary states the port restores no update check.
   - Known: `getLatestReleases()` returns `[]` unconditionally; only the changelog modal has live behaviour.
   - Recommendation: port it as it works today (the channel answers `[]`, honouring `checkForUpdatesOnStartup`) and state that in the plan and summary so nobody reads the port as having restored an update check.

3. **D-09 drop candidates.** RESOLVED (2026-12-18): nothing is dropped; `detectVCRedist` and the `asset-root-check` log
   are both ported (D-09's default), by the sub-phase that owns their callers. Nothing inventoried looks disproportionately hard outside core flows. The only reasonable candidates are `detectVCRedist` (Windows-only, ~not live-testable by the operator) and the `asset-root-check` log. Default is to port both.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo | All Rust work | yes | 1.99.1 | - |
| Node | jest, gates, sidecar stub | yes | 22.23.4 | - |
| pnpm | scripts | yes | 10.28.0 | - |
| Windows / Linux machines | Live link/quit checks there | not at this gate | - | CI three-OS matrix; live checks move to Phase 99 (D-11) |

No missing blocking dependencies. Note: a bloated default cargo target directory has made crate tests crawl on this
machine before; `CARGO_TARGET_DIR=../GameLib-gate-target` is the known workaround.

## Validation Architecture

### Test Framework

| Property | Value |
|----------|-------|
| Framework | `cargo test` (domain crates + `--bin gamelib-shell`); jest with projects `Backend`, `Common`, `Frontend`, `Preload`, `Meta` |
| Config file | `src-tauri/Cargo.toml`; `jest.config.js` + per-project configs; `.github/workflows/rust-test.yml` (3-OS matrix), `.github/workflows/test.yml` |
| Quick run command | `cd src-tauri && cargo test --bin gamelib-shell <module_filter> 2>&1 \| tail -40` or `cargo test -p <crate> 2>&1 \| tail -40`; TS side: `pnpm exec jest --selectProjects Backend --runTestsByPath <file> 2>&1 \| tail -40` |
| Full suite command | `pnpm test:ci 2>&1 \| tail -60` and `cd src-tauri && cargo test --workspace 2>&1 \| tail -60`, plus `pnpm check:ipc-contract`, `pnpm planning-gates`, `pnpm smoke:sidecar` |

### Phase Requirements -> Test Map

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| RET-01 / SC1 | Link parse: both URL forms, runner validation, `gui` values, gog arg dropping, altExe containment, quote escaping | unit (goldens from TS `protocol.ts`) | `cargo test -p gamelib-app links` | No, Wave 0 of 98.4 |
| RET-01 / SC1 | Confirm dismissal = "Don't launch"; decline = no launch; Steam never gets args | unit | `cargo test -p gamelib-app links_confirm` | No, Wave 0 of 98.4 |
| RET-01 / SC1 | D-05 unknown game raises + messages; `--no-gui` exits after dismissal; no auto-exit while an in-app dialog is up | unit with fake ports | `cargo test --bin gamelib-shell links_native` | No, Wave 0 of 98.4 |
| RET-01 / SC1 | Cold-start link waits for dispatchers and holds `installGame` until `frontendReady` | unit with fake ports | `cargo test --bin gamelib-shell links_native` | No, Wave 0 of 98.4 |
| RET-01 / SC1 | Second launch focuses; second launch with a link delivers it (unix socket, Windows pipe) | integration, per-OS in CI | `cargo test --bin gamelib-shell single_instance` | Yes (forward target changes) |
| RET-01 / SC2 | Quit decision table incl. failed reads, sentence composition (named/several/unnamed/download/bridge-only) | unit (goldens from TS `quitHandler.ts`) | `cargo test -p gamelib-app quit` | No, Wave 0 of 98.4 |
| RET-01 / SC2 | Teardown order: queue marked quitting before any kill; step failure does not strand the quit; single-flight | unit with fake ports | `cargo test --bin gamelib-shell quit` | No, Wave 0 of 98.4 |
| RET-01 / SC2 | All triggers (close, app menu, tray, `quit` channel) call the one path; close still hides to tray when configured | unit / source-level | `cargo test --bin gamelib-shell quit_routing` | Partly (`tray.rs` `quit_routing_*`) |
| RET-01 / SC2 | Exit finishes inside `ExitBudget::DEFAULT` with no sidecar child | existing harness | `cargo test -p gamelib-proc` and `cargo test --bin gamelib-shell exit` | Yes |
| RET-01 / SC4 | Non-native renderer channel set is empty | unit on generated contract | `cargo test --bin gamelib-shell every_renderer_channel_is_native` | No, Wave 0 of 98.4 |
| RET-01 / SC4 | Each ported channel matches recorded TS behaviour | golden per family | `cargo test -p <crate>` + `pnpm check:ipc-contract` | No, per plan |
| RET-01 / SC4 | READY-gated work runs at Rust boot (sign-in pass starts, GOG hand-offs released) | unit | `cargo test --bin gamelib-shell boot` | No, Wave 0 of 98.4 |
| RET-01 / SC4 | SC4 files absent and stay absent (`bootstrap.ts`, `processGuards.ts`, `*Registration.ts`, `protocol.ts`, `quitHandler.ts`, named leftovers) | jest Meta gate | `pnpm exec jest --selectProjects Meta -t "sidecar registrations absent"` | No, Wave 0 of 98.5 |
| RET-04 / SC3 | Vault used with flag in a dev build; 0600; symlink refused; other values use keyring | unit (runs under `cfg(dev)`) | `cargo test --bin gamelib-shell vault` | Yes (`info_secrets.rs`, `steam_secrets.rs`, `humble_secrets.rs` tests) |
| RET-04 / SC3 | Vault code absent from a release binary | binary check on the local packaged gate build + compile check | `grep -a -c gamelib-dev-secret-vault <built binary>` must print 0; `cd src-tauri && cargo check --features tauri/custom-protocol` | No, Wave 0 of 98.5 |
| RET-04 / SC3 | No Keychain prompt on repeated `pnpm tauri:dev` launches | manual-only (OS prompt) | live gate, D-11 | n/a |

### Sampling Rate
- **Per task commit:** the scoped `cargo test` filter or single jest file for the touched family, plus scoped prettier.
- **Per wave merge:** `cargo test --bin gamelib-shell`, touched crates' `cargo test -p`, `pnpm exec jest --selectProjects Backend Meta`, `pnpm check:ipc-contract`.
- **Per sub-phase close:** full suite command + three-OS CI green. No live smoke before the end (D-11).
- **Phase gate:** full suite green, then the single operator live gate (links warm/cold incl. `--no-gui`, quit from each trigger incl. download and running game, dev-vault launches, one local packaged build, Phase 93 checks 1, 2, 3, 5, 6 and the "Also check" items).

### Wave 0 Gaps
- [ ] Golden recorders against the real TS **before** each port, in particular `protocol.ts`, `quitHandler.ts`, `config.ts`/`game_config.ts` write shapes, `online_monitor.ts`, `utils/uninstaller.ts`, bridge drivers, `moveNative.ts`, `oauthLoginCapture.ts`. They cannot be recorded after deletion.
- [ ] `src-tauri/crates/gamelib-app/` (or chosen crate) created and added to the `-p` list in `rust-test.yml`.
- [ ] A no-sidecar test fixture for the shell crate (managed state without `SidecarState`).
- [ ] Framework install: none.

## Security Domain

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | yes | OAuth code capture (`oauthCaptureLogin`) keeps its runner allow-list, https-only URL check and capture rules; codes never logged |
| V3 Session Management | yes | Steam/Humble sessions stay in Rust keyring sources; the quit path keeps the steamcm drain (owed go-online) |
| V4 Access Control | yes | Renderer allow-list (`relay_channel_verdict`) stays in front of the router; no new Tauri capability grants; store-embed remains without a `remote` grant |
| V5 Input Validation | yes | `nativeChannels.json` arg schemas with valid/invalid vectors; `deep_link_decision` for links |
| V6 Cryptography | no new use | Keyring unchanged |
| V8 Data Protection | yes | Dev vault (plaintext) compiled out of release builds; 0600 + `O_NOFOLLOW` kept in dev |
| V12 Files and Resources | yes | Contained-path checks for altExe, `GamesConfig/<app>`, renderer-supplied paths; `gamelib-safety` for deletes |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Crafted `gamelib://` link launches an arbitrary executable or passes runner flags | Elevation of privilege | altExe containment, gog `-` arg drop, confirm with escaped display (bidi and control characters), default "Don't launch" |
| Path traversal in `appName` on settings write | Tampering | `isContainedGameConfig` equivalent / single-plain-segment check already in `gamelib-store` host |
| Renderer-supplied path to move/import/open | Tampering | plausible-absolute-path check + open policy shared fixture |
| Renderer-triggered recursive delete (uninstall, Reset, remove copies) | Tampering / DoS | guarded removal with protected roots and known-install overlap refusal |
| Open-URL to arbitrary scheme | Spoofing | `open_external_scheme_check` + exact-URL allow-list |
| Another local process feeding the single-instance socket/pipe | Spoofing | existing per-user socket/pipe ACL, 4 KiB read cap, `protocol_url_arg` validation; keep on the new path |
| Dialog dismissal interpreted as consent | Elevation of privilege / DoS | fail-closed answer mapping (Pattern 2) |

## Sources

### Primary (HIGH confidence, read this session)
- `src/backend/sidecar/*.ts`, `src/backend/{protocol,quitHandler,config,game_config,online_monitor}.ts`, router and mirror modules under `src/backend/storeManagers/`
- `src-tauri/src/{main,sidecar,terminate_veto,app_lifecycle,tray,native_router,relay_commands,info_secrets,steam_secrets,humble_secrets,launch_dispatch,engine_dispatch,gog_dispatch,dialogs}.rs`
- `src-tauri/src/ipc_contract.rs` (channel sets, computed difference)
- `src/backend/__tests__/*ShimSchedule.test.ts`, `package.json`, `src-tauri/tauri.conf.json`, `.github/workflows/{rust-test,test,release-tauri}.yml`
- Installed crate sources: `tauri-2.x/src/lib.rs` (`is_dev`), `tauri-build-2.6.3/src/lib.rs` (`cfg_alias`), `tauri-plugin-dialog-2.7.2/src/lib.rs`, `tauri-plugin-deep-link-2.x/src/lib.rs`
- `.claude/skills/gamelib-conventions/SKILL.md` (Rust shutdown contract)
- `.planning/ROADMAP.md`, `.planning/REQUIREMENTS-v0.11.md`, the three folded todos

### Secondary / Tertiary
- None. No web sources were needed.

## Metadata

**Confidence breakdown:**
- Channel and surface inventory: HIGH (computed from the generated contract and handler bodies)
- Boot, quit, links, dev-vault seams: HIGH (read in both TS and Rust)
- Per-area Rust effort and plan counts: MEDIUM (estimates, A1)
- Dead-code findings: MEDIUM (grep over non-test code; re-run before deleting)

**Research date:** 2026-12-17
**Valid until:** the next phase that lands on `src/backend/` or `src-tauri/src/`; re-run the channel-set difference at plan time
