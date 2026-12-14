# Phase 92 handoff: what 92.1, 92.2, 93, 98 and 99 owe, read whole

**Base:** `f5f0a6a79c` (the parent of `e0b38cebfd`, the first commit whose subject matches `^[a-z]+\(92-[0-9]{2}\)`, `docs(92-01)`, 2026-12-11).
**Head when written:** `34b73a289a` (92-25's own docs, validation and CI-record commits follow it).
**Written by:** 92-25 (D-20), from the `## Owed forward` section of every `92-NN-SUMMARY.md`, 92-02's `## Flagged rows`, and the `deltas.json` diff since the base.
**Read this whole file before planning 92.1 or 92.2.** ROADMAP Phase 92.1 and 92.2 point here (`**Handoff from 92**`).

## CI proof

Branch the operator named: `phase-92-gog-rust` (answered up front in the dispatch, quoted in the SUMMARY).

**Not run yet.** 92-25 Task 4 did not push: the pre-push scan found a home path in one unpushed commit (see `## Local proof (92 end)` and the scan line at the end of `92-VALIDATION.md`). When the operator clears it and Task 4 runs, `rust-test.yml` and `test.yml` run URLs go here and in `## CI proof (92 end)`.

## Review findings (92-REVIEW.md)

One row per finding of `92-REVIEW.md` (0 critical, 7 warning, 5 info). Written by 92-35; every row has an owner.

| finding | disposition | where |
|---|---|---|
| WR-01 | fixed | 92-33; delta `gog-redist-update-abort-answers-abort` |
| WR-02 | fixed | 92-34; deltas `gog-playtime-drain-keeps-late-sessions` and `gog-playtime-drain-single-flight` |
| WR-03 | deferred to 92.1-05 | planned there: the `Running elevated` line's folders as `<path>` (todo `2026-12-13-gog-running-elevated-log-line-names-the-folders`, created by 92.1-05) |
| WR-04 | fixed | 92-27 (`runner::resolve_in` fails closed with no public directory) |
| WR-05 | fixed | 92-33 (`gog_setup` answers `gog_setup:bad-args` for a non-plain app name) |
| WR-06 | fixed | 92-27 (activity table keyed by owner and a 64-bit argv hash; only a record's creator finishes it) |
| WR-07 | deferred to 92.1-16 | it deletes `gogOracle/harness.ts` with the GOG TS |
| IN-01 | accepted | the idle seam is owed to a later op (D-13); WR-06 removed its secret cost |
| IN-02 | deferred to 92.1-18 | the op tables are 92.1's to finish; carried as a checklist line in `92.1-18-PLAN.md` |
| IN-03 | todo | `.planning/todos/pending/2026-12-13-gog-setup-wine-step-failure-counts-as-finished.md` (medium; needs a delta over the setup goldens, and the first real Mac `gog_setup` is its live check) |
| IN-04 | todo | `.planning/todos/pending/2026-12-13-gog-mirror-writer-spawn-failure-drops-frames.md` (minor) |
| IN-05 | todo | `.planning/todos/pending/2026-12-13-gog-request-builders-interpolate-ids-unencoded.md` (minor) |

## Gap closure notes (92-27..92-35)

- 92-28 was closed as superseded: the jest oracle test it targeted (`library.oracle.test.ts`) was deleted by 92.1-16 (`867a79c73e`); no code change.
- 92-32 fixed the `shutdown_comet_stub` race in the test (`b36c9e7923`: `token.is_cancelled()` decides `shutdown`, not select poll order), from CI run 49218031543 (the macos job; the ubuntu job aborted earlier in the shell crate). It is not yet re-proven on CI; 92-36's run is the proof.
- Not a 92 defect, will keep the shell crate red on the 92-36 run: `gamelib-shell` `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` (`src/steamlaunch_dispatch.rs:2320`) fails on ubuntu and macos. It is in `deferred-items.md` and todo `2026-12-08-steamlaunch-dispatch-delete-route-test-red-on-linux-ci`.
- Context for pushing: pushing needs `NODE_OPTIONS=--max-old-space-size=12288` for the full-heap prettier run; the bridgeSessionEnd DI-ceiling fix is quick `d3cd1fecfb`; the jest oracle deletion is 92.1-16.

## How the entries are written

- `- [92-NN] <line>` is one `## Owed forward` line of that plan's SUMMARY, verbatim (the SUMMARY's own quoting and bold kept). A line that names several phases is in each section it names. Line counts: 92.1 38, 92.2 17, 93 2, 98 1, 99 8; closed inside 92: 76; deltas: 62.
- A line that names no phase and no plan is filed under the phase that can act on it and says so.
- 92-25 owes no code. What it checked: `## Local proof (92 end)` and `## CI proof (92 end)` in `92-VALIDATION.md`.

## 92.1

Cut-over of the GOG TypeScript: the shell wires the Rust ops, the shims and bus-event bridges until 93, and `gogOracle/` and the TS go (D-19: 92 deleted none of them).

- Deleting `src/backend/testUtils/gogOracle/` with the gog TS: the three schedule tests `humbleShortcutsShimSchedule`, `engineWineShimSchedule` and the two `*PortComplete` lists name the oracle files as callers (92-25 fix); drop those entries in the same commit.

- [92-01] 92.1: every log line the gate names (the native-path line per GOG channel, the mirror full-frame line, the `[Gog]` runner lines) exists with that exact text and is pinned by a reachability test.
- [92-02] 92.1: deletes the rows and cells set to 92.1 together with their files.
- [92-03] 92.1: moves each op that gains a channel from its slice's `cli_only_ops` to `ops`, and relaxes the scaffold's empty-`ops` assertion in the same commit.
- [92-05] 92.1: when it deletes `games.ts` and `resumeProgress.ts`, it drops or re-points the regex-source check in `meta/__tests__/gogRedact.test.ts` in the same commit.
- [92-06] 92.1: records the `facade` golden from the TS before deleting it, then deletes `gogOracle/` with the TS and keeps every golden.
- [92-10] 92.1 deletes `gogOracle/launchRig.ts` with `gogOracle/`.
- [92-14] 92.1: the shell builds `GogCtx` on the shared `Arc<LaunchCtx>`, and ops before install answer `<op>:not-ready`.
- [92-15] "92.1: moves `gog_probe_session` to `OPS` and wires it into the TS probe pass's GOG arm, bounded by abort id `gogdl-get-credentials`."
- [92-15] **92.1:** `credentials::ABORT_ID` is `gogdl-get-credentials`; the Rust epoch and the TS `sessionEpoch.ts` one are two counters until the pass is wired to `gog_probe_session`'s `epoch`.
- [92-16] "92.1: a TS listener turns `gogInstallAwaitingUser` frames back into `installAwaitingUser-<app>` until 93; the shell supplies `ui()` and `dialogs()`."
- [92-16] **92.1:** `GamelibSetupSteps::check_wine` answers only `reply.ok`; the persisted Wine write (`persist_game_wine`, `global_wine_version`) of `checkWineBeforeLaunch` belongs to the shell's settings merge. `GamelibSetupSteps` calls the real engine, Wine and launch functions and is not exercised by the replay (which scripts `SetupSteps` from the recorded calls); the first run of `gog_setup` on a Mac or Windows machine is the live check for it (Phase 99 on Windows).
- [92-17] "92.1: native `authGOG` passes its raw argument to `gog_login`; `logoutGOG` stays a send (D-14) and logs a `gog_logout` error answer; the shell installs `ShellLoginWindow` via `with_login_window`; macOS `STORE_LOGOUT_COOKIE_DOMAINS` takes `gamelib_gog::auth::GOG_COOKIE_HOSTS` (the `EPIC_COOKIE_DOMAINS` precedent)."
- [92-17] "92.1: the TS `gogSignInChanged` listener (`steamSignInChanged` shape) maps `signedIn`/`signedOut` to `noteSignInSucceeded`/`noteSignedOut('gog')` and `verdict` to `applySignInVerdict`; the Rust `Verdict` emitter lands with the probe-pass port (D-22)."
- [92-17] **92.1:** the sign-out answers are `gog_logout:cookies-remain`, `credentials-remain`, `store-unavailable` and `cancelled`; the `logoutGOG` send should log them (a cookie-remain answer is the case T-91.1-26 made Epic show the user). The shell's login-window cookie calls for the label `gog-cookie-clear-no-window` route to the macOS default data store.
- [92-17] **92.1:** `gog_login` answers `{status: "error"}` for an exchange gogdl accepted without a token and for a run that could not start (a log line each); the TS rejected the second.
- [92-18] "92.1: the shell emits `gogLibraryChanged`; the TS `GogLibraryMirror` validates its keys (with `missingInstallFolders`) strictly; reachability tests pin `gog library mirror: full frame sent` and `gog library: install folder missing for`; the D-09 todo closes once the Rust library serves the app."
- [92-18] **92-20 and 92.1:** `gog_refresh` takes `[{ disableLogs? }, host]`; the shell supplies `disableLogs` from the global setting. The runner log's rotation belongs to the runner's own writer: this crate never claims it (`rotate: false`), so the shell must keep rotating the gog runner log at boot.
- [92-18] **92.1:** boot ordering: the version-change cache clear is ordered before or serialized with the startup `gog_refresh`; the listener already makes a clear that lands in a pass drop its batch, but a clear that lands before the pass's generation read is not seen as a clear (nothing in the pass predates it).
- [92-19] "92.1: makes `getGOGLinuxInstallersLangs` and `get/setPrivateBranchPassword` native over `gog_linux_installer_languages` and `gog_branch_password_{get,set}`; moves the shortcuts inputs and the `callTool` offline check to `gog_product_api`, `gog_executable`, `gog_check_offline_installer`."
- [92-19] **92.1:** the shell appends the runner host to `gog_install_info`, `gog_list_updateable` and `gog_check_offline_installer`; `gog_install_info` takes `[appName, platform?, { branch?, build? }?, host]` with `null` for a left-out middle argument (the op also accepts them left out); an app name that is not plain is `bad-args`; `gog_executable`'s error is the text the TS threw, not a `<op>:` code; `gog_list_updateable` answers `gog_list_updateable:builds-unavailable` when a game's builds list cannot be had (the TS rejected); the callTool offline check's `pushGameToLibrary` is the caller's.
- [92-20] "92.1: adds `presence::quit_drain` to `handle_exit`'s drains as `gog-presence` in `ExitBudget::DEFAULT` (`hold_exit_drain_open` on overrun); starts the keep-alive from the boot task; runs `boot::init_bounded` with the shell's Mac arch probe under the shared `LIBRARY_INIT_TIMEOUT` after the version-change clear (D-11); calls `boot::when_online` and `presence::on_online` at the online transition; wires `playtime::drain_when_online` at boot and `presence::setting_changed` to `disableGOGPresence`; makes `clearCache` (`gog_achievements`) a Rust op over `achievements::clear`; hands a boot `redistQueue` element to the TS download queue and 32-bit verdicts to the Windows-reinstall offer."
- [92-20] "92.1: moves each `presence.rs` and `boot` op that gains a channel from `CLI_ONLY_OPS` to `OPS`."
- [92-20] **92.1 (boot wiring detail):** `boot::init` runs the online legs itself when the app is online and answers `onlineLegs: "owed"` when it is not; the shell then calls `boot::when_online` (or `gog_boot_when_online`) at the transition, which runs the manifests restore, the redist check and the user reconcile. `playtime::clear_stranded_lock` is part of `init`; `playtime::drain_when_online` is the separate boot call (it logs the disabled-sync debug line and owes the drain when offline), and `presence::set_when_online` the presence one. `init` reads `disableLogs` from the global setting itself; the CLI op has no argument for it. The 20 s sweep delay and the probe (`lipo`, `file` through `gamelib-proc`, each bounded) are the shell's.
- [92-20] **92.1:** the refresh a cut boot op started is the library's shared single flight: it ends with the token at exit, not with the boot op's bound.
- [92-21] "92.1: adds the D-12 typed DM shims for `gog_install`/`gog_update` (`deletedBy: 93`), has the facade pass `collectKnownInstalls` into the 92-23 ops until 92.2's Rust census, runs `addShortcuts` and `checkInstalledMacArch` after a done install, and turns `gogProgress` frames into `progressUpdate-<app>` bus events until 93."
- [92-21] **92.1:** the shim answers: `{status: 'done' | 'error' | 'abort', error?}`; `gog_install` is `[{appName, path, platformToInstall, installDlcs?, installLanguage?, build?, branch?}, host]` and rejects with `gog_install:failed`, `:already-running`, `:bad-args` or `:shutdown`; `gog_update` is `[appName, overwrites | null, host]` (the overwrites may be left out) with the same texts under `gog_update:`. An aborted update now answers `abort`, so the DM shim treats it as an install treats it. The TS DM sends no `gameStatusUpdate done` for an install and the op sends none (the update does, as the TS did). A caller that passed `sdlList`, `dependencies` or `unattended` must leave them out (the decoders are strict). `gogProgress` frames carry the renderer's `progressUpdate` payload. The password argument is not an op argument: it is the stored branch password (`branches::set_branch_password` drops the cached install info when it changes).
- [92-22] "92.1: makes `syncGOGSaves` native over `gog_sync_saves` (handler checks `SYNC_FLAGS` first; zod entry goes) and deletes `save_sync.ts`; its gog arm becomes a `gogDefaultSavePaths` shim in the legendary `saveShims.ts` shape (`[{ appName, alreadyDefined, documents }]`, Documents read TS-side), scheduled to 92.2."
- [92-22] **92.1 (the shim):** `gog_default_save_paths` is `[{appName, alreadyDefined?, documents?}, RunnerHost]` and answers `[{name, location}]`; `documents` is the Documents folder the TS read itself (`readWindowsShellFolder('Personal')` on Windows, `paths.knownFolder('documents')` elsewhere) or `null` when it could not; the app name must be plain, a path at most 4096 UTF-16 units with no NUL. `gog_sync_saves` is `[{appName, arg, locations?}, RunnerHost]` (`locations: null` or left out is the TS `undefined`) and answers the text gogdl printed; its rejections are the fixed `gog_sync_saves:bad-args`, `:failed`, `:shutdown`, and `gog_default_save_paths:failed`, `:bad-args`, `:shutdown`. The renderer's zod `syncGOGSaves` entry must carry the four-word enum the legendary channel has.
- [92-22] **Pipe order:** over a real process the two pipes are read apart, so `gog_sync_saves`'s answer holds both lines but the kernel orders them (`saves_stub.rs` asserts the contents, not the order); the golden replay compares the order the scripted chunks arrive in. (no phase is named in the line; filed here as the live or follow-up owner)
- [92-23] "92.1: the facade passes `removal` (`collectKnownInstalls`, `protectedRootsFor`, `titleForKnownKey` per key) into `gog_uninstall` and `gog_move_install` until 92.2's census; runs `removeShortcuts`/`removeNonSteamGame` after a done uninstall and `addShortcuts` after a good import; hands an import's `redistQueue` element to the download queue; moves the five ops to `ops` when they gain channels."
- [92-23] **92.1 (the shims):** `gog_uninstall` is `[appName, {shouldRemovePrefix?}, {knownInstalls: [{key, path}] | null, protectedRoots?: [..], knownTitles?: {key: title}}, host]` and answers `{stdout, stderr, refused?: true | failed?: true}`; a refusal is the answer with `removalRefusedNotice` already sent, so the shim must not send a second notice. Its rejections are the fixed `gog_uninstall:failed` (not installed, a record with no folder, an elevated launch that could not start), `:already-running`, `:bad-args` and `:shutdown`. `gog_move_install` is `[appName, newInstallPath, removal, host]`, answers `{status: 'done' | 'error', error?}` and rejects `:failed` (a setup that failed after the move), `:could-not-start`, `:already-running`, `:bad-args`, `:shutdown`. `gog_repair` answers the run's `{stdout, stderr, fullCommand, error?, abort?}` (or `{stderr, stdout}` with no credentials) and rejects `:already-running`, `:bad-args`, `:shutdown`. `gog_import` answers the same plus `redistQueue?`, with an `error` for a refused or failed import, and rejects `:bad-args` (a folder that is not an absolute path without a dot segment), `:failed` (a `null` answer from gogdl), `:already-running`, `:shutdown`. `gog_force_uninstall` is `[appName]` and answers `null`.
- [92-23] **Todos filed (the todo gate passes):** `2026-12-13-gog-import-answers-done-when-the-install-info-is-unavailable` (medium, code) and `2026-12-13-gog-running-elevated-log-line-names-the-folders` (minor, windows; `elevation.rs`'s `Running elevated <program> <args>` line is 92-16's and names the install and support folders; the `uninstall--win32--` and `move--win32--` goldens replay it verbatim, so `gog-uninstall-logs-name-no-path` did not touch it). (no phase is named in the line; filed here as the live or follow-up owner)
- [92-24] "92.1: makes `getAvailableCyberpunkMods` and `setCyberpunkModConfig` native over the two CLI-only ops, moved to `ops`."
- [92-24] **92.1:** `gog_cyberpunk_mods` is `[]` and answers `string[]`; `gog_set_cyberpunk_mod_config` is `[{enabled, modsToLoad}]` (strict: an extra member is `gog_set_cyberpunk_mod_config:bad-args`) and answers `null`; neither takes a host.
- [92-24] **92.1:** the shell must hand `launch` a `GamelibLaunchSteps` built with `LaunchHosts { runner, prepare, tools }` from the process (this crate reads no environment); `prepare.wine` carries the Wine host's environment and the Darwin release.
- [92-26] "92.1: adds the `RoutedHooks` gog arm in `src-tauri/src/legendary_hooks.rs` over `GogHooks` (shell `LaunchSource`) and updates its static side-table test in the same commit; presence and playtime move from the sidecar to gog; `wine_settings_write` stays on the sidecar until 98."
- [92-26] **92.1:** the shell's `LaunchSource` returns `Option<Arc<GogCtx>>`, the process hosts (`LaunchHosts { runner, prepare, tools }`, read at the call) and `--no-gui`; `hooks()` for the GOG arm must be handed the same `GogCtx` the cut-over ops use, because presence, the library and the installed list are state on it. Another runner's name, no context and the two undefined hooks answer `unavailable`.
- [92-26] **92.1:** a hook's `Err` is any non-answer, `failed` or `unavailable`; the funnel treats both as a failed hook, so nothing in the shell may branch on the word for gog beyond logging it.

## 92.2

- [92-01] 92.2: runs the gate on a signed build installed over the previous signed build.
- [92-01] The Required literals table in `92.2-HUMAN-UAT.md` is the source of the exact text for 92-14, 92-17, 92-18 and 92-20 to 92-24.
- [92-02] 92.2: deletes the 92.2 rows and resolves every F-L, F-S, F-D and F-U flag (remove the surviving caller in 92.2, or move the row to that caller's phase at 92.2 plan time).
- [92-05] 92-13 … 92-24: replay every real transcript; 92-25 keeps the leak-test floor; 92.2 reuses `meta/gogRedact.ts` for nile or forks it.
- [92-07] 92.2: a synthetic launch, comet or save-sync case here stays owed live (gate items 2 and 4; comet by goldens, D-07). Of those, launch and comet are real here (the operator allowed it and the title is native); only save-sync is synthetic.
- [92-12] 92.2: a synthetic save-sync case stays owed live (gate item 4); the remote-config answers of golden/saves are synthetic too.
- [92-21] "92.1: adds the D-12 typed DM shims for `gog_install`/`gog_update` (`deletedBy: 93`), has the facade pass `collectKnownInstalls` into the 92-23 ops until 92.2's Rust census, runs `addShortcuts` and `checkInstalledMacArch` after a done install, and turns `gogProgress` frames into `progressUpdate-<app>` bus events until 93."
- [92-21] **Note on the DLC removal's Wine call (unrecorded):** the TS passed no `wait` to `runWineCommand`; `wait: false` is written. If a live DLC removal races the update's own run, set it true. (no phase is named in the line; filed here as the live or follow-up owner)
- [92-22] "92.1: makes `syncGOGSaves` native over `gog_sync_saves` (handler checks `SYNC_FLAGS` first; zod entry goes) and deletes `save_sync.ts`; its gog arm becomes a `gogDefaultSavePaths` shim in the legendary `saveShims.ts` shape (`[{ appName, alreadyDefined, documents }]`, Documents read TS-side), scheduled to 92.2."
- [92-22] "92.2: makes `getDefaultSavePath` native once the nile and sideload `''` arms are gone; the shell then supplies `documents` (gamelib-shortcuts reader on win32)."
- [92-22] "92.2: a synthetic save-sync case stays owed live (gate item 4)."
- [92-22] **A todo for 92.2 (not filed here, the todo gate wants its three keys by hand):** `LaunchSaveWine` can answer `""` (the launch crate logs `Couldn't get wine path` and returns it), and the TS pushed that as the location. `gogdl save-sync ""` is then run. No recording holds it, so it was kept at parity; a location with an empty folder should be left out like an unreadable Documents.
- [92-22] **Live:** nothing here ran a real `gogdl save-sync` (the 92-07 transcripts are synthetic and owed live, gate item 4), a real Windows registry read, or a real Wine prefix's `winepath`. (no phase is named in the line; filed here as the live or follow-up owner)
- [92-23] "92.1: the facade passes `removal` (`collectKnownInstalls`, `protectedRootsFor`, `titleForKnownKey` per key) into `gog_uninstall` and `gog_move_install` until 92.2's census; runs `removeShortcuts`/`removeNonSteamGame` after a done uninstall and `addShortcuts` after a good import; hands an import's `redistQueue` element to the download queue; moves the five ops to `ops` when they gain channels."
- [92-23] "92.2: the Rust census replaces `removal.knownInstalls` and `knownTitles`."
- [92-24] "92.2: a synthetic 92-07 launch or comet transcript stays owed live to gate item 2; comet stays goldens-only (D-07)."
- [92-26] "92.2: deletes `SidecarManagerHooks` and the TS `ManagerHooks` channel; the `refusal--` hooks cases go with it."

### 92-02's flagged rows (F-L, F-S, F-D, F-U)

| Row | Flag | Surviving caller | That caller's phase |
|---|---|---|---|
| `getLaunchSettings` (engineWine) | F-L | `storeManagers/legendary/router/legendaryRouterGame.ts` via `launchSettingsFor` | 98 (`LegendaryRouterGame`) |
| `engineKeyFor` | F-L | `legendaryRouterGame.ts` | 98 |
| `engineKeyFor` | F-S | `storeManagers/steam/engine/engineSync.ts` | 96 (the bottle lifecycle rows that list it) |
| `engineKeyFor` | other | `sidecar/engineWineResolvers.ts` | 98 (settings validation, per its row comment) |
| `trackedKill` | F-L | `legendaryRouterGame.ts` | 98 |
| `createRustLoginWindowSeam`, `registerLoginWindowSeam`, `createLoginWindowSeamSlot`, `classifyCookieRead` | F-D | `sidecar/oauthLoginCapture.ts`, `oauthLoginFlowRegistration.ts`, `runnerAuthFlowRegistration.ts` | no schedule row of their own |
| (same four) | F-D | `sidecar/devEpicCookieSweepRegistration.ts` | 98 (`registerDevEpicCookieSweepFlow`) |
| `addShortcuts`, `removeShortcuts` | F-L, F-S | `legendaryRouterGame.ts`, `steam/router/steamRouter.ts` | 98, 98 (`SteamRouterGame`) |
| `removeNonSteamGame` | F-L | `legendaryRouterGame.ts` | 98 |
| `recomputeHumbleOwnership` | F-S | `sidecar/steamFlowRegistration.ts` (`handleRefreshLibrary`) | 98 |
| launchPortComplete glue `launchEngineStep.ts` `[runLaunchEngineStep, launchSettingsFor]` | F-L | `legendaryRouterGame.ts` (`launchSettingsFor`) | 98 |

One more item for the 92.2 and 92.1 planners: `askForceUninstall` (92.1) carries `wiring: ['registerLaunchManagerHooks']`, but that hooks registration lives until 92.2 (D-16). When 92.1 deletes the row, the wiring ownership must move to a 92.2 hooks row.

## 93

- [92-16] "92.1: a TS listener turns `gogInstallAwaitingUser` frames back into `installAwaitingUser-<app>` until 93; the shell supplies `ui()` and `dialogs()`."
- [92-21] "92.1: adds the D-12 typed DM shims for `gog_install`/`gog_update` (`deletedBy: 93`), has the facade pass `collectKnownInstalls` into the 92-23 ops until 92.2's Rust census, runs `addShortcuts` and `checkInstalledMacArch` after a done install, and turns `gogProgress` frames into `progressUpdate-<app>` bus events until 93."

## 98

- [92-26] "92.1: adds the `RoutedHooks` gog arm in `src-tauri/src/legendary_hooks.rs` over `GogHooks` (shell `LaunchSource`) and updates its static side-table test in the same commit; presence and playtime move from the sidecar to gog; `wine_settings_write` stays on the sidecar until 98."

## 99

- [92-05] The win32 and linux twins, and nothing else, are owed a live capture on their OS (Phase 99).
- [92-16] **92.1:** `GamelibSetupSteps::check_wine` answers only `reply.ok`; the persisted Wine write (`persist_game_wine`, `global_wine_version`) of `checkWineBeforeLaunch` belongs to the shell's settings merge. `GamelibSetupSteps` calls the real engine, Wine and launch functions and is not exercised by the replay (which scripts `SetupSteps` from the recorded calls); the first run of `gog_setup` on a Mac or Windows machine is the live check for it (Phase 99 on Windows).
- [92-16] **Phase 99 (Windows live check):** todo `2026-12-12-gog-v1-setup-passes-the-language-as-productid`.
- [92-21] **Phase 99 (the first run on a machine):** nothing in this plan ran a real Windows install, a real Linux `postinst.sh` or a real DLC uninstaller: the Windows setup path is the 92-16 code replayed from the recording, the Linux and DLC paths are covered by their ports and by unit tests only.
- [92-22] **Live:** nothing here ran a real `gogdl save-sync` (the 92-07 transcripts are synthetic and owed live, gate item 4), a real Windows registry read, or a real Wine prefix's `winepath`. (no phase is named in the line; filed here as the live or follow-up owner)
- [92-23] **Phase 99 (the first run on a machine):** nothing here ran a real rsync, robocopy, `unins000.exe`, Wine prefix or UAC prompt: the process answers, the elevated launches and the Wine calls are scripted from the recordings; the guard's deletes ran for real over a fake profile only.
- [92-24] **Phase 99 (the first run on a machine):** nothing here ran a real gogdl or comet, a real Wine or CrossOver launch, or a real REDmod deploy. The production `GamelibLaunchSteps::prepare_wine_launch` (begin, hook, finish over `gamelib-launch`) is covered by the launch crate's own goldens and by the scripted replay of the hook, not by a replay of this crate's wiring of them; the tracer covers the native mac path over the real stub.
- [92-26] **Phase 99 (the first run on a machine):** nothing here ran a real gogdl, comet or Galaxy; the process proofs are over the stub binary. Comet's real exit and a real `Galaxy` session at GameLib's exit are the live gate's.

## Closed inside 92

Owed-forward lines whose owner was another 92 plan. Each ends `— met: <where>`; a line 92 could not close would end `— re-owed to 92.1: <why>` (and be repeated under 92.1). Evidence is the receiving plan's SUMMARY section that names the item (best match by the line's identifiers, then the identifiers checked against the crate sources), or a 92-25 source scan where the line is an invariant over many plans.

- [92-01] The Required literals table in `92.2-HUMAN-UAT.md` is the source of the exact text for 92-14, 92-17, 92-18 and 92-20 to 92-24. — met: the table is `## Required literals` of `.planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md` (its Owner column names 92-14, 92-17, 92-18, 92-20 and 92-24); 92.2's gate plan Task 1 re-checks each row against the code at the 92.2 build head, as that table says
- [92-03] Every Rust plan (92-13 … 92-24, 92-26): adds its ops only to its own module's SLICE (`cli_only_ops`) and `route`, never edits lib.rs, ctx.rs or Cargo.toml unless it runs alone in its wave, and keeps tests/scaffold.rs green. — met: every Rust plan's op sits in its own slice (`cargo test -p gamelib-gog --test scaffold` is green in `## Local proof (92 end)` of `92-VALIDATION.md`)
- [92-04] 92-16: reuses the `pub` `powershell_literal` and adds no second escaper. — met: `92-16-SUMMARY.md` `## Accomplishments`
- [92-05] 92-13 … 92-24: replay every real transcript; 92-25 keeps the leak-test floor; 92.2 reuses `meta/gogRedact.ts` for nile or forks it. — met: `## Local proof (92 end)` of `92-VALIDATION.md` (every family replays with `compared N floor N`, no floor lowered in history)
- [92-05] 92-07 extends `pnpm capture:gog` with the install lifecycle cases. — met: `92-07-SUMMARY.md` `## Token check`
- [92-07] 92-11, 92-12 and 92-13 … 92-24: replay every lifecycle transcript; 92-21 replays `info-capture-title` and `install-capture-title`; 92-23 uses `layouts/uninstall-capture-title.json`; 92-25 keeps the leak-test floor. — met: `## Local proof (92 end)` of `92-VALIDATION.md` (every family replays with `compared N floor N`, no floor lowered in history)
- [92-08] 92-15: fix quirk (a) for credentials, and fix quirk (b), each in its own commit with a `deltas.json` entry. — met: `92-15-SUMMARY.md` `## Accomplishments`
- [92-08] 92-17: fix quirk (a) for login. Add a delta wherever `gog_logout` departs from the recorded TS order or makes the cookie step fatal. — met: `92-17-SUMMARY.md` `## Accomplishments`
- [92-08] 92-15 / 92-17: replay `golden/auth` with `compared N floor N`, and leave the `MANIFEST.json` floors alone. — met: `92-15-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`); `92-17-SUMMARY.md` `## Accomplishments`
- [92-09] 92-18: land D-09 as one commit and one `deltas.json` entry over every `premise: D-09` case; fix quirks (a), (b), (c), each in its own commit with a delta, or say in the SUMMARY why one stays parity. — met: `92-18-SUMMARY.md` `## Deltas`
- [92-09] 92-19: the `gog_install_info` key stops carrying the password (quirk d; the builds query keeps it, GOG needs it); fix quirk (e); each with a delta. Replay `pinned-status--darwin`. — met: `92-19-SUMMARY.md` `## What was built`
- [92-09] 92-18 / 92-19: replay `golden/library` with `compared N floor N`; leave the `MANIFEST.json` floors alone. Quirks (g) and (h) are new: decide in 92-18 whether the timestamp loss in the batch stays parity or gets a delta. — met: `92-18-SUMMARY.md` `## What was built`; `92-19-SUMMARY.md` `## Replay`
- [92-10] 92-24 and 92-26: replay golden/launch (92-24) and golden/hooks (92-26) with `compared N floor N`; leave the `MANIFEST.json` floors alone. — met: `92-24-SUMMARY.md` `## Counts and floor`; `92-26-SUMMARY.md` `## Counts and floors`
- [92-10] 92-24: fix (a) the REDmod success check, (b) cross-chunk comet redaction, (c) killing comet on every runner outcome (D-17), each in its own commit with a `deltas.json` entry; (d) per D-13. — met: `92-24-SUMMARY.md` `## Counts and floor`
- [92-10] 92-12: presence, playtime and save-sync internals stay in their families; golden/hooks pins only the hook answers. — met: `92-12-SUMMARY.md` `## Accomplishments`
- [92-11] 92-13: replay golden/parsers with `compared N floor N`, every transcript directory included; leave the floors alone. — met: `92-13-SUMMARY.md` `## Compared counts and floors`
- [92-11] 92-16: check elevation.rs against every golden/elevation vector with a vector floor; replay setup-- and redist--. The above-cap vectors are 30004, not 30001 (see deviation 1); `batchLength` is the number the cap compared. — met: `92-16-SUMMARY.md` `## Accomplishments`
- [92-11] 92-21 / 92-23: replay golden/install with `compared N floor N`; fix quirks (a)-(c), and (d) from this plan, each in its own commit with a `deltas.json` entry, or say why one stays parity. — met: `92-21-SUMMARY.md` `## Replay`; `92-23-SUMMARY.md` `## Replay`
- [92-12] 92-22: replay golden/saves with `compared N floor N`, 92-07's save-sync transcripts included; keep (a) as parity; fix (b) and (d) each in its own commit with a `deltas.json` entry; (c) per D-13. — met: `92-07-SUMMARY.md` `## Deviations from Plan`; `92-22-SUMMARY.md` `## Replay`
- [92-12] 92-20: replay golden/presence_playtime with `compared N floor N`; fix (e) in its own commit with a `deltas.json` entry; log no token or URL (T-92-55). — met: `92-20-SUMMARY.md` `## Replay`
- [92-12] COVERAGE.md: presence.gog.com POST/DELETE `users/{id}/status`; gameplay.gog.com POST/GET `games/{id}/users/{galaxyUserId}/sessions` and GET `clients/{id}/users/{id}/achievements`; remote-config GET `clients/{clientId}`; gogdl `save-sync` are all scripted here. — met: `92-COVERAGE.md` lists every one of these endpoints against its `http.rs` builder, and `92-coverage-gate.py` fails the CI planning gate when one goes missing
- [92-13] 92-14: `run_gogdl` prepends `--auth-config-path <auth_json>` to `GogdlCommand::to_argv()`; golden_runner checks the rest of the request. — met: `92-14-SUMMARY.md` `## What was built`
- [92-13] 92-21: `progress_sink.rs` calls `begin_run`, `on_pipe_chunk`, `finish_run`, holds one `ResumeBaselines` per ctx, clears an app's baseline where games.ts:521 did, and compares golden/install progress emits through `tests/parser_deltas`. — met: `92-21-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-13] 92-24: builds `GogdlCommand::Launch` after resolving exe precedence, the `--` drop and the REDmod swap; replays golden/launch argv through it. — met: `92-24-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-13] 92-15 / 92-17 / 92-19 / 92-22 / 92-23: read gogdl output through `parse::output`; fix each quirk the table assigns you per D-13. — met: `92-15`, `92-17`, `92-19` and `92-22`/`92-23` read gogdl output through `parse::output` (`## What was built`/frontmatter `provides:` of each SUMMARY)
- [92-13] 92-22: the any-arg save-sync case (`SaveSyncFlag` cannot express it) replays there as the closed-set fix; drop `UNEXPRESSIBLE` from `golden_argv.rs` when it does. — met: `92-22-SUMMARY.md` `## Deviations from Plan` 2 and 5 (the case is compared to the refusal; `UNEXPRESSIBLE` is kept on purpose because it names the TS recording, which still holds the any-arg call)
- [92-14] 92-15 … 92-24 and 92-26: gogdl only via `run_gogdl`, GOG HTTP only via the `http` builders and `send`, gog stores only via `stores::cache`/`stores::store`; a missing endpoint is added by the first plan needing it, alone in its wave. — met: 92-25 source scan, `gamelib-gog/src` holds no `Command::new`, `spawn_helper`, `ProcRunner` or `reqwest` outside `bin/gogdl_stub.rs`, and the direct `fs` calls left are game-folder files (install, info, manifests, redist, REDmod, keep-saves), not the JSON stores
- [92-14] A plan that sets `RunOptions::idle_timeout` on an op records a named `deltas.json` key; 92-18/92-19 keep the `gog_version` arm. — met: `92-18-SUMMARY.md` `## Deltas`; `92-19-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-14] 92-20: `gog_playtime_sync_queue` expires after 360 minutes; the TS read its `lock` with `has` (no expiry). — met: `92-20-SUMMARY.md` `## What was built`
- [92-14] **The delta key `gog-http-bare-axios-bounded`** is named in `http.rs` and this summary but is in no `deltas.json` yet (every family's file is `{}` and the recordings hold requests, not timeouts). The first plan whose op sends a bare-axios builder (92-15 users, 92-18 galaxy releases, 92-20 sessions) writes it into its family's `deltas.json` with the 30 s reason. — met: `92-15-SUMMARY.md` `## Accomplishments`; `92-18-SUMMARY.md` `## Deltas`; `92-20-SUMMARY.md` `## Replay`
- [92-14] **92-22 (save sync):** a corrupt `saveTimestamps.json` (and `privateBranches.json`) opens read-only: it reads as empty, its bytes are copied aside as `<name>.corrupt.<time>.json`, and every write is refused with `PermissionDenied`. The TS `clearInvalidConfig` reset the file and carried on, so its next timestamp write succeeded. The save-sync flow must survive a refused write; `tests/stores.rs` pins the behaviour. — met: `92-22-SUMMARY.md` `## Replay`
- [92-14] **Every op plan that calls a builder** validates what it interpolates: the builders write ids, app names, client ids and the galaxy user id into the URL as the TS templates did (raw, as `users_request` is the one place the TS encoded). An app name from the renderer needs a URL-safe check at the op boundary, as `legendary`'s `is_url_safe_app_name` does. — met: every op that takes an app name from the renderer checks it with `library::reads::is_plain_app_name` (`presence.rs`, `playtime.rs` and the library ops) and answers `bad-args`; recorded in 92-19 `## Owed forward` ("an app name that is not plain is `bad-args`") and in 92-20/92-22/92-23's `bad-args` answers
- [92-14] **`meta_request` has a 64 MiB body cap** (the TS had none on `arraybuffer`); a plan that reads a larger manifest raises `META_MAX_BODY`, not the default. — met: no 92 plan reads a manifest over the cap and `META_MAX_BODY` is unchanged at 64 MiB in `http.rs` (92-19 `## What was built`, `manifest.rs`)
- [92-15] "92-17: `gog_login` seeds via `credentials::seed_from_login` and passes the fresh token to `user::user_details`; `gog_logout` calls `credentials::clear` at the TS position; move `login--`/`channel--`/`logout--` out of `OWNED_BY_92_17`; add the login parse-failure delta key." — met: `92-17-SUMMARY.md` `## Deviations from Plan`
- [92-15] "92-18 … 92-24 and 92-26: credentials only via `auth::credentials::get`; never cache or log a token outside `credentials.rs`." — met: 92-25 source scan, `access_token()` is read only from a `credentials` answer (`presence.rs`, `playtime.rs`, `achievements.rs`, `boot/init.rs`); `92-18`, `92-19`, `92-24` SUMMARYs name `auth::credentials::get`
- [92-15] **92-17:** the replay's `login_step` in `golden_auth.rs` is a hand-run copy of the first half of the sign-in (the `auth --code` run, `isLoggedIn`, the `expired` delete, `seed_from_login`, `user_details` with the fresh token); once `gog_login` exists the case should call it, and `LOGIN_FLOW_LINES` (the two lines the flow logs) then joins the compared logs. The sign-out case's `store`, `authJson`, `logs`, `rust` and `loginWindow` facets are skipped for 92-17 to compare. — met: `golden_auth.rs` module doc (`credentials--darwin--cache-hit-after-login` begins with a sign-in that is the real `gog_login` op; `login_step` and `LOGIN_FLOW_LINES` are gone)
- [92-15] **92-17:** `user::GivenCredentials { access_token, user_id }` is what `user_details` takes; `login` accepts a `null` answer in the TS (`Login::Accepted` keeps that, 92-13), so the Rust login must refuse it or name the parity. — met: `92-13-SUMMARY.md` `## Quirk table`; `92-17-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-15] **92-18 and 92-20:** `gog-http-bare-axios-bounded` is registered; their builders (`galaxy_releases_request`, the sessions pair) are covered by it and need no new key. — met: `92-18-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`); `92-20-SUMMARY.md` `## What was built`
- [92-16] "92-20: the boot redist check uses `redist::{read_redist_manifest, required_redist_list, queue_element}` and 92-14's redist-repository builder; no second manifest reader." — met: `92-14-SUMMARY.md` `## What was built`; `92-20-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-16] "92-21: install runs `setup::setup` after a Windows download and `withdraw_install_after_setup_failure` when it fails (games.ts:580-606), replaying `install--win32--setup-failure-withdrawal`; update calls setup with `install_redist = false` (games.ts:1668); a `gog-redist` update calls `redist::update_redist` with merged dependencies (games.ts:1430-1439) and its progress sink." — met: `92-21-SUMMARY.md` `## What was built`
- [92-16] "92-23: move calls setup with `install_redist = false` (games.ts:1056); uninstall and DLC removal use `elevation::{gog_uninstall_step, run_elevated_steps}` and the setup notices and lead wait." — met: `92-23-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-16] **92-20:** `redist--darwin--offline` is `checkForRedistUpdates`' gate and is in `OWNED_BY_92_20` of `golden_setup.rs`; replay it there and move the name out of the list. The push-adds and push-skips-existing cases are replayed here through the op (`queuedAppNames`), so 92-20 only decides when to call it. — met: `92-20-SUMMARY.md` `## Deviations from Plan`
- [92-16] **92-18 / 92-21:** `withdraw_install_after_setup_failure` writes the `installed` store and pushes `pushGameToLibrary` to the renderer but cannot refresh the in-memory installed map (`refreshInstalled`): `LibraryState` is empty until 92-18. The install flow calls it after the withdrawal. — met: `92-18-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`); `92-21-SUMMARY.md` `## What was built`
- [92-16] **92-23:** `announce_uninstall_elevation` and `announce_dlc_removal_elevation` are ported with their keys (they ship in `gamelib.json`, pinned by `golden_setup_keys_are_the_recorded_keys_and_all_ship`); only the setup notice has a recording. — met: `92-23-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-17] **92-18:** the library's `games` key and `installed.json`'s `installed[].appName` are what `logout.rs` reads for the kept entries; if 92-18 renames either, `installed_library_entries` follows. — met: `92-18-SUMMARY.md` `## Deltas`
- [92-17] **92-25:** the five delta keys above belong in the phase's delta ledger; `gog-logout-cleanup-runs-every-step` has no recorded case, only `tests/logout_paths.rs`. — met: `## Deliberate behaviour changes` below (every key added since the phase base, with its file and plan)
- [92-18] "92-19: adds ops, arms and `mod` lines to `library/mod.rs` only; puts the offline-installer check in its own file, called at the head of `library::load_local`; replays `PREFIXES_92_19`/`CASES_92_19` in its own binary over `tests/library_golden/mod.rs` (the D-09 premise case under the D-09 key); never edits `refresh.rs`, `gamesdb.rs`, `overlay.rs`, `info_file.rs` or `mirror.rs`." — met: `92-19-SUMMARY.md` `## Deviations from Plan`
- [92-18] "92-20: replays `init--` in its own binary over `tests/library_golden/mod.rs`; boot init calls `library::refresh::refresh` and `overlay::apply_mac_arch`." — met: `92-20-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-18] "92-19 … 92-23: every GOG library or installed-map write goes through `mirror::commit`." — met: 92-25 source scan, installed-map writes go through `write_installed` and `mirror::commit` (`92-19`, `92-21` SUMMARYs)
- [92-18] **92-19:** the file to fill is `library::check_for_offline_installer_changes` in `library/mod.rs` (an empty async fn at the head of each installed game's load, called when online); `tests/library_golden/mod.rs` reads text bodies only (a `bodyBase64` exchange is refused naming the case) and refuses `installInfo`/`privateBranches` seeds: extend both there. `PREFIXES_92_19` lists 13 prefixes (47 cases) and `D09_CASES` in `golden_library.rs` is 92-18's list of the cases it expects the Warning in; 92-19's own cases that seed an installed game with no folder need the same expectation under the D-09 key. — met: `92-19-SUMMARY.md` `## Deviations from Plan`
- [92-18] **92-21:** `withdraw_install_after_setup_failure` (92-16) and every install-flow write of `installed.json` call `library::overlay::refresh_installed(ctx)` afterwards, which loads the map, commits one frame and keeps the missing-folder set current; the in-memory library entry of a newly installed game is set through `LibraryInner::set_game` and `mirror::commit`. — met: `92-16-SUMMARY.md` `## Accomplishments`; `92-21-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-18] **92-20 and 92.1:** `gog_refresh` takes `[{ disableLogs? }, host]`; the shell supplies `disableLogs` from the global setting. The runner log's rotation belongs to the runner's own writer: this crate never claims it (`rotate: false`), so the shell must keep rotating the gog runner log at boot. — met: `92-20-SUMMARY.md` `## What was built`
- [92-18] **92-17 note kept:** `logout.rs` reads the library `games` key and `installed.json`'s `installed[].appName`; neither was renamed. — met: `92-17-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-18] **92-25:** the four delta keys above belong in the phase's delta ledger. — met: `## Deliberate behaviour changes` below (every key added since the phase base, with its file and plan)
- [92-19] "92-20: depends on 92-19; boot init calls `library::manifest::create_missing_gogdl_manifest` and never ports it again." — met: `92-20-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-19] "92-21 / 92-23: builds and install info come from `library::{branches, install_info}`; the branch password reaches gogdl only as `Secret` after `--password`." — met: `92-21-SUMMARY.md` `## What was built`; `92-23-SUMMARY.md` `## What was built`
- [92-19] **92-20:** `create_missing_gogdl_manifest(ctx, host, app, token)` does not create the `manifests` folder (the TS boot did, before it); its failure lines are `Unable to get data of <app>: <fixed reason>` (the import stdout's length as `stdoutLength: <N>`), so `init--darwin--import-unparseable`'s recorded `<JSON_PARSE_ERROR excerpt=yes>` needs a delta of the 92-15 kind. The rig already decodes `bodyBase64` and reads seeded files in the recording's key order; `online_of` is unchanged for `init--`. The manifest restore is replayed here against the recorded gen-1 and gen-2 `disk`. — met: `92-15-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`); `92-20-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-19] **92-21:** the install flow calls `install_info::install_info` for the sizes and `library::overlay::refresh_installed` after every `installed.json` write; a changed branch password must go through `branches::set_branch_password` (it drops the cached info). — met: `92-21-SUMMARY.md` `## What was built`
- [92-19] **92-23:** an `import` flow that wants the manifest restored calls `manifest::create_missing_gogdl_manifest` after it has written the installed record. — met: `92-23-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-19] **92-25:** the four new delta keys above, and the D-09 key's extended text, belong in the phase's delta ledger; `golden_library.rs` now asserts a subset of `deltas.json`'s keys and `golden_library_reads.rs` the whole set. — met: `## Deliberate behaviour changes` below (every key added since the phase base, with its file and plan)
- [92-20] "92-26: `GogHooks` calls `presence::{hook_set_presence, hook_clear_presence}` and `playtime::update_gog_playtime`; it adds no presence or playtime logic." — met: `92-26-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-20] **92-25:** the four `presence_playtime` keys and the two `library` keys above, and the D-09 key's extended text, belong in the phase's delta ledger; `golden_library_reads.rs` pins the whole `library` key set and `golden_library.rs` a subset. — met: `## Deliberate behaviour changes` below (every key added since the phase base, with its file and plan)
- [92-20] **92-21 / 92-24:** the install and launch flows that end a play session call `playtime::update_gog_playtime` through 92-26's `GogHooks` with the two times as ISO 8601 text. — met: `92-21-SUMMARY.md` `## What was built`; `92-24-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`); `92-26-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-21] "92-23: reuses `game::{Status, InstallPorts, log_writer, send_game_status, disk_size}`, `game::update::uninstaller_product_ids` and `tests/install_golden/mod.rs`; adds its `PREFIXES_92_23` replay to `golden_install.rs` and the `KnownInstalls` op argument with its first readers (move, uninstall)." — met: `92-23-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-21] **92-23:** `InstallPorts` has a fourth field, `windows_paths` (production: the host is Windows); a replay of a Windows recording made with POSIX paths sets it false. `uninstaller_product_ids(install_path) -> io::Result<Vec<(ini file name, productID)>>` is name-ordered and leaves out a file with no `[InstallSettings]` `productID`. The rig reads its seed back from `installed.before`, `disk.install` (zero-filled files of the recorded size), `disk.gogdlConfig` (the setup seed), `input.branchPassword`, `input.maxWorkers` (or the `--max-workers` a recorded call was handed) and `input.user`; a 92-23 case with another seed extends `build_world` there. An op that owns one app's run claims its abort id the way `install` does (`claim_abort_id` and `AbortClaim::scope`). — met: `92-23-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-21] **92-24 / 92-26:** `GogHooks` ends a play session through `playtime::update_gog_playtime` with the two times as ISO 8601 text (92-20's finding); nothing here calls it. — met: `92-20-SUMMARY.md` `## What was built`; `92-24-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`); `92-26-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-21] **92-25:** nine `golden/install` delta keys belong in the phase's delta ledger: the nine in the table above (`golden_install.rs` holds them in `DELTAS`; the file holds these and 92-16's two). — met: `## Deliberate behaviour changes` below (every key added since the phase base, with its file and plan)
- [92-22] "92-23: uninstall calls `saves::sync_saves::forget_timestamps(ctx, app)` (TS `syncStore.delete(id)`) and never opens `GogStore::SaveTimestamps` itself." — met: `92-23-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-22] "92-26: the `sync_saves` hook calls `saves::sync_saves::sync_saves(ctx, host, app, flag, Some(&locations))` with `SyncDirection::flag()` and the game's `gogSaves` setting." — met: `92-26-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-22] **92-26:** a native Linux build now yields no save locations from `gog_default_save_paths` (quirk (c)); whatever the hook holds in `gogSaves` for one is what it passes to `sync_saves`, which syncs exactly those locations. — met: `92-26-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-22] **92-18's two lines** (the manifest parse failure and the remote-config failure) are now keyed here; if 92-18's file gains its own keys, the two keys here can go with them. — met: `92-18-SUMMARY.md` `## What was built`
- [92-23] "92-26: `GogHooks::force_uninstall` calls `game::uninstall::force_uninstall(ctx, app)` (`Err` -> `HookError`) and adds no installed-list logic." — met: `92-26-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-24] **92-26:** `GogHooks::launch` builds a `LaunchRequest` (app name, `LaunchArguments`, caller args, the funnel's log hand-off, the process's `RunnerHost`) and awaits `launch::launch(ctx, &GamelibLaunchSteps::new(ctx, hosts), request)`; the answer is `{launched, rotated}` and the exception path is already inside. It adds `launch/hooks.rs` and the `mod hooks;` line to `launch/mod.rs`, extends `tests/launch_golden/mod.rs` for `golden/hooks`, and owns the `-`-leading app name refusal (T-92-144) and the comet process and exit proofs (T-92-136: a real comet child through `gamelib-proc`, SIGKILL, the 5 s exit budget). Its stub cases add comet through the host env. — met: `92-13-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`); `92-14-SUMMARY.md` `## What was built`; `92-26-SUMMARY.md` frontmatter (`provides:`, `key-decisions:`)
- [92-24] **92-26:** `launch::steps::prefix_updated_hook` is the gog `launchHooks.prepareLaunch` (setup, then `launching`); `GogHooks` needs no copy of it. — met: `92-26-SUMMARY.md` `## Accomplishments`
- [92-24] **92-25:** the seven delta keys above belong in the phase's delta ledger; `golden_launch.rs` holds them in `DELTAS` and `golden/launch/deltas.json` holds their reasons. — met: `## Deliberate behaviour changes` below (every key added since the phase base, with its file and plan)
- [92-26] **92-25:** the three delta keys above belong in the phase's delta ledger; `golden_hooks.rs` holds them in `DELTAS` and `golden/hooks/deltas.json` holds their reasons. — met: `## Deliberate behaviour changes` below (every key added since the phase base, with its file and plan)

## Deliberate behaviour changes (deltas.json keys added in 92)

Every key added since the base in `src-tauri/crates/*/tests/fixtures/golden/*/deltas.json`. 92.2 maps each to a gate item in `92.2-HUMAN-UAT.md` or marks it goldens-only. Two keys in the range came from 91.2 commits, not 92 (marked).

| key | file | plan |
|---|---|---|
| `gog-credentials-parse-failure-logs-length-only` | `gamelib-gog/…/auth/deltas.json` | 92-15 |
| `gog-credentials-put-fenced-by-sign-in-epoch` | `gamelib-gog/…/auth/deltas.json` | 92-15 |
| `gog-http-bare-axios-bounded` | `gamelib-gog/…/auth/deltas.json` | 92-15 |
| `gog-http-transport-error-fixed-category` | `gamelib-gog/…/auth/deltas.json` | 92-17 |
| `gog-login-parse-failure-logs-length-only` | `gamelib-gog/…/auth/deltas.json` | 92-17 |
| `gog-logout-cleanup-runs-every-step` | `gamelib-gog/…/auth/deltas.json` | 92-17 |
| `gog-logout-cookie-failure-answers-error` | `gamelib-gog/…/auth/deltas.json` | 92-17 |
| `gog-logout-error-fixed-words` | `gamelib-gog/…/auth/deltas.json` | 92-17 |
| `gog-hooks-force-uninstall-pushes-the-removed-game` | `gamelib-gog/…/hooks/deltas.json` | 92-26 |
| `gog-hooks-sync-saves-failure-line-has-a-fixed-word` | `gamelib-gog/…/hooks/deltas.json` | 92-26 |
| `gog-hooks-wire-refusals-are-the-funnels` | `gamelib-gog/…/hooks/deltas.json` | 92-26 |
| `gog-import-failures-carry-no-runtime-text` | `gamelib-gog/…/install/deltas.json` | 92-23 |
| `gog-install-folder-name-error-says-why` | `gamelib-gog/…/install/deltas.json` | 92-21 |
| `gog-install-language-defaults-to-en-us` | `gamelib-gog/…/install/deltas.json` | 92-21 |
| `gog-install-post-steps-run-in-ts` | `gamelib-gog/…/install/deltas.json` | 92-21 |
| `gog-install-refuses-an-app-in-flight` | `gamelib-gog/…/install/deltas.json` | 92-21 |
| `gog-lifecycle-post-steps-run-in-ts` | `gamelib-gog/…/install/deltas.json` | 92-23 |
| `gog-lifecycle-refuses-an-app-in-flight` | `gamelib-gog/…/install/deltas.json` | 92-23 |
| `gog-move-logs-name-no-path` | `gamelib-gog/…/install/deltas.json` | 92-23 |
| `gog-move-old-folder-delete-through-safety` | `gamelib-gog/…/install/deltas.json` | 92-23 |
| `gog-move-undoes-when-the-record-fails` | `gamelib-gog/…/install/deltas.json` | 92-23 |
| `gog-progress-bus-events-are-sidecar-frames` | `gamelib-gog/…/install/deltas.json` | 92-21 |
| `gog-redist-update-abort-answers-abort` | `gamelib-gog/…/install/deltas.json` | 92-33 |
| `gog-required-redist-sorted-scan` | `gamelib-gog/…/install/deltas.json` | 92-16 |
| `gog-setup-bus-events-are-sidecar-frames` | `gamelib-gog/…/install/deltas.json` | 92-16 |
| `gog-uninstall-logs-name-no-path` | `gamelib-gog/…/install/deltas.json` | 92-23 |
| `gog-update-abort-answers-abort` | `gamelib-gog/…/install/deltas.json` | 92-21 |
| `gog-update-clears-the-resume-baseline` | `gamelib-gog/…/install/deltas.json` | 92-21 |
| `gog-update-dlc-uninstallers-scanned-in-name-order` | `gamelib-gog/…/install/deltas.json` | 92-21 |
| `gog-update-keeps-the-installed-branch` | `gamelib-gog/…/install/deltas.json` | 92-21 |
| `gog-comet-disabled-log-is-not-observed` | `gamelib-gog/…/launch/deltas.json` | 92-24 |
| `gog-comet-redacts-tokens-across-chunks` | `gamelib-gog/…/launch/deltas.json` | 92-24 |
| `gog-comet-stopped-on-every-launch-outcome` | `gamelib-gog/…/launch/deltas.json` | 92-24 |
| `gog-launch-prefix-log-names-no-path` | `gamelib-gog/…/launch/deltas.json` | 92-24 |
| `gog-launch-runner-rejection-text-is-fixed` | `gamelib-gog/…/launch/deltas.json` | 92-24 |
| `gog-redmod-logs-to-the-game-log-under-gog` | `gamelib-gog/…/launch/deltas.json` | 92-24 |
| `gog-redmod-success-launches-the-game` | `gamelib-gog/…/launch/deltas.json` | 92-24 |
| `gog-gamesdb-404-keeps-cached-entry` | `gamelib-gog/…/library/deltas.json` | 92-18 |
| `gog-install-and-game-info-reads-a-copy` | `gamelib-gog/…/library/deltas.json` | 92-18 |
| `gog-install-info-key-omits-branch-password` | `gamelib-gog/…/library/deltas.json` | 92-19 |
| `gog-install-info-parse-failure-logs-length-only` | `gamelib-gog/…/library/deltas.json` | 92-19 |
| `gog-library-log-no-response-body` | `gamelib-gog/…/library/deltas.json` | 92-18 |
| `gog-library-reconciles-install-state-and-marks-missing-folder` | `gamelib-gog/…/library/deltas.json` | 92-18 |
| `gog-linux-update-unknown-is-not-an-update` | `gamelib-gog/…/library/deltas.json` | 92-19 |
| `gog-manifest-restore-parse-failure-logs-length-only` | `gamelib-gog/…/library/deltas.json` | 92-20 |
| `gog-redist-check-parse-failure-logs-length-only` | `gamelib-gog/…/library/deltas.json` | 92-20 |
| `gog-update-cdn-failure-logs-the-axios-category` | `gamelib-gog/…/library/deltas.json` | 92-19 |
| `gog-progress-fresh-state-per-run` | `gamelib-gog/…/parsers/deltas.json` | 92-13 |
| `gog-progress-last-match-wins` | `gamelib-gog/…/parsers/deltas.json` | 92-13 |
| `gog-progress-whole-lines` | `gamelib-gog/…/parsers/deltas.json` | 92-13 |
| `gog-progress-zero-is-a-value` | `gamelib-gog/…/parsers/deltas.json` | 92-13 |
| `gog-playtime-drain-keeps-late-sessions` | `gamelib-gog/…/presence_playtime/deltas.json` | 92-34 |
| `gog-playtime-drain-single-flight` | `gamelib-gog/…/presence_playtime/deltas.json` | 92-34 |
| `gog-playtime-drain-offline-skips-post` | `gamelib-gog/…/presence_playtime/deltas.json` | 92-20 |
| `gog-playtime-lock-expires` | `gamelib-gog/…/presence_playtime/deltas.json` | 92-20 |
| `gog-playtime-queue-never-expires` | `gamelib-gog/…/presence_playtime/deltas.json` | 92-20 |
| `gog-presence-playtime-failure-logs-status-only` | `gamelib-gog/…/presence_playtime/deltas.json` | 92-20 |
| `gog-linux-native-builds-have-no-save-locations` | `gamelib-gog/…/saves/deltas.json` | 92-22 |
| `gog-save-path-documents-read-by-the-caller` | `gamelib-gog/…/saves/deltas.json` | 92-22 |
| `gog-save-path-logs-no-path` | `gamelib-gog/…/saves/deltas.json` | 92-22 |
| `gog-save-path-manifest-parse-failure-logs-no-excerpt` | `gamelib-gog/…/saves/deltas.json` | 92-22 |
| `gog-save-path-remote-config-failure-line-names-the-axios-category` | `gamelib-gog/…/saves/deltas.json` | 92-22 |
| `gog-sync-saves-arg-is-a-closed-set` | `gamelib-gog/…/saves/deltas.json` | 92-22 |
| `legendary-run-under-a-claimed-id-never-displaces-the-claim` | `gamelib-legendary/…/flows/deltas.json` | 91.2 commit, not 92 |
| `move-windows-robocopy-copies-then-deletes-through-safety` | `gamelib-legendary/…/move/deltas.json` | 91.2 commit, not 92 |
