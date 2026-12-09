# GameLib

## What This Is

GameLib is a public fork of Heroic Games Launcher that adds Steam as a first-class supported platform. Where Heroic covers Epic Games, GOG, and Amazon Games, GameLib extends this with full Steam library integration — browse, install, and launch Steam games from the same interface. It targets gamers who want a single unified launcher instead of switching between clients.

## Core Value

One launcher that manages your entire game library across Epic, GOG, Amazon, and Steam — without needing to open Steam, Epic, or GOG separately.

## Current State

**Shipped: v0.10 Foundations — 2026-11-20** (Phases 47, 61–81 including 66.1–66.4; 26 phases, 531 plans; `package.json` still 0.8.0). The backend and shell are on firmer foundations, and most of the Steam stack now runs in Rust. The backend has no module-level mutable state: every service is built at boot and injected, every child process goes through one process runner, and IPC payloads and persisted stores are schema-checked and versioned. The renderer has one state system (GlobalStateV2) and a shared `GameInfo` core with per-store shapes. In Rust: executable scanners, the depot download pipeline, Steam's local file formats, the Steam CM client (sign-in, owned apps, PICS; steam-user and steam-session deleted) and the install/uninstall/update polls. User-facing: one Engine control for Windows games from every store on macOS, Steam game updates, a theme gallery and editor, IsThereAnyDeal store search in the user's currency, and restart-on-Play replacing the Steam restart hold. All six v0.9 audit debts are closed. See `MILESTONES.md` and `milestones/v0.10-*`.

**The v0.10 close was an override closeout with tech debt.** The audit (`milestones/v0.10-MILESTONE-AUDIT.md`) is `tech_debt` with no blockers: requirements 17/17, phases 26/26 verified (72, 74 and 81 closed `human_needed`), integration 7/7, flows 7/7. Phase 81's 1026 waiting-edge UAT item was deferred by the operator. 210 open planning artifacts were acknowledged with markers; the same 140 v0.8 evidence-table rows stay open because gsd-core cannot mark a table row. See `STATE.md › Deferred Items`.

<details>
<summary>Current State as it stood before the v0.10 close (v0.9 entry and per-phase v0.10 notes)</summary>

**Shipped: v0.9 Steam Bridge & Engine — 2026-11-06** (Phases 51–60; `package.json` still 0.8.0). On macOS, Windows-only Steam games now run against the user's native Mac Steam client through the bridge, with no Windows Steam client in a bottle. That includes SteamStub/DRM-wrapped titles, games that need web-API auth tickets, online multiplayer in both bridge modes, and Mac Steam's own Shift+Tab overlay. When CrossOver is missing, its trial has expired or it is broken, a pinned Wine-Staging + DXVK build managed by GameLib takes over. GameLib no longer opens an authenticated Steam logon at launch, browse or Play, so Mac Steam's Friends list stays signed in. Detected known fixes can be shared through an opt-in relay. See `MILESTONES.md` and `milestones/v0.9-*`.

**The v0.9 close was verified, with tech debt.** All 10 phases passed verification, and the audit (`milestones/v0.9-MILESTONE-AUDIT.md`) is `tech_debt` with no blockers: requirements 17/17, integration 8/9, flows 7/7. The one partial seam is S9 (install-time bottle engine vs DRM mode). 782 open planning artifacts were acknowledged and deferred without markers; see `STATE.md › Deferred Items`.

**Earlier milestones:** v0.8 Tauri Shell (shipped 2026-10-16, override closeout) and v0.1 Steam Platform are archived in `milestones/`. v0.2–v0.6 are recorded as shipped in `MILESTONES.md`, and their phase directories are under `milestones/v0.N-phases/`. v0.7 Steam Native Install was never formally closed (Phase 23 gaps G-23-01/G-23-02 are open).

**Phase 79 (Rust CM client replacing steam-user and steam-session) complete 2026-11-16.** Steam's CM network is reached from Rust. The in-repo `gamelib-steamcm` crate (on steam-vent) with `gamelib-steamcm-cli` does anonymous and signed-in CM logon, owned apps, PICS, depot keys, manifest request codes, redeem, Refresh and enrichment. Sign-in (QR, credentials, SteamGuard) is the Steam Web API `IAuthenticationService`. One long-lived session reconnects across network drops and sleep/wake. `steam-user`, `steam-session` and the TS go-offline wrap are deleted, pinned out by `steamCmPortComplete.test.ts`. The Rust logon keeps Mac Steam's Friends list signed in. Sign-in reads the persona name with `Player.GetPlayerLinkDetails`, because the friend-data request signed Friends out (found and fixed live in UAT C). The Mac Steam owned-apps path ships OFF by default (`GAMELIB_STEAM_MAC_PATH=on`) until its "playing Spacewar" presence is fixed. Live UAT parts A, B and C were approved, and post-deletion CI shows no phase-79 failures (rust-test green on 3 OSes). 44/44 plans; verification 7/7 (re-verified after fixes). Review: 2 critical, both fixed (7744eeb7f: in-flight ops retry after a rebuild; 63b3b470e: `getClient()` resolves a held lease per call); 21 warnings in `todos/pending/2026-11-16-phase-79-review-warnings.md`.

**Phase 80 (Steam install, uninstall and update polling state machines in Rust) complete 2026-11-16.** The Steam install, uninstall, update and running-app polls run in the Tauri-free `gamelib-steampoll` crate, which also owns the ACF install/update readers, the restart hold, download progress, the Windows `RunningAppID` probe and the copy-removal paths. The shell drives it via `steampoll_*` rustInvoke channels (TS signatures unchanged), and per-tick side effects reach the sidecar as acked state events (`steamPollEventRegistration.ts`). The TS loops, registries, `steam_restart_hold` store and the `GAMELIB_STEAM_POLLS`/`PollsImpl` flag are deleted, pinned out by `steamPollsPortComplete.test.ts`. Delete gate: live UAT 1-6 pass, parity APPROVED; post-deletion live smoke 7-9 pass; rust-test green on 3 OSes. 33/33 plans; verification 10/10. Review (`80-REVIEW.md`): 2 critical, 21 warnings, 14 info, open. A-CR-01 (installdir-derived library root can delete in another library) is inherited from the deleted TS; B-CR-01 (state events unacked after READY are never replayed) is new, and shares a fix with the replay-ordering warnings (per-app seq guard).

**Phase 76 (Engine-correct bottle for DRM-mode launches, v0.9 audit S9) complete 2026-11-17.** A SteamStub title no longer launches in DRM mode over a bottle the Wine-Staging fallback initialised. The DRM branch of the bridge launch runs the engine switch to CrossOver before the launch (or refuses it with the TCP path's wording). Gap closure (76-03..05) fixed the case the first live UAT exposed: a marker-less pinned bottle was mislabelled CrossOver because CrossOver's own pre-flight probe adds a `Timestamp` to its conf. Now DXVK-macOS in the bottle outranks a Timestamp, a `crossover` marker contradicted by DXVK-macOS is distrusted, bridge bottle creation records a `pinned` or `crossover` marker (D-07a), and the DRM branch reconciles the marker before the CrossOver pre-flight. DEBT-01 complete. 5/5 plans; re-verification 10/10; live UAT items 6-8 pass (heal a mislabelled bottle, pinned marker at creation with CrossOver hidden, switch and DRM launch after CrossOver returns). Review (`76-REVIEW.md`): 0 critical, 3 warnings open (WR-01: read-only marker readers on the TCP/Wine-tools paths do not apply the DXVK distrust rule; WR-02: reconcile persists a guessed pin id; WR-03: marker write errors are swallowed).

**Phase 74 (Steam game updates) complete 2026-11-14.** GameLib detects pending updates for Steam-registered and bridge games (installed ACF build and depot manifests against PICS) and shows them on the card and game page. Bridge games update through a delta download in the Rust depot pipeline; Steam-registered games are handed to Mac Steam via InstallApp, with a retry once Steam starts. Unattended auto-updates are attempted once per build per session. STEAM-01 and STEAM-02 are complete. Live gate passed after four gap-closure rounds (UAT 30 items, final items 29-30 pass); review WR-01/WR-02 (update-poll edge cases) are deferred as todos.

**Phase 75 (Steam local file formats in Rust) complete 2026-11-14.** Steam's local files are read and written in Rust: text VDF/KV1 (`libraryfolders.vdf`, `appmanifest_*.acf`, `installscript.vdf`, `registry.vdf`, `localconfig.vdf`, the Valve client manifest), binary `shortcuts.vdf` (lossless codec, byte-identical round trip), the local library scan and Steam root discovery (macOS/Linux/Windows registry), all in the Tauri-free `gamelib-steamfiles` crate with a `gamelib-steamfiles-cli` for headless tools. The ACF format has one codec (`gamelib-steamfiles::acf`, re-exported by `gamelib-depot`); the TS ACF writer, every TS reader, both D-08 dev flags and the `@node-steam/vdf` and `steam-shortcut-editor` packages are deleted and pinned out by `steamFilesPortComplete.test.ts`. A truncated ACF no longer hangs the sidecar (the old parser spun forever). Parity: 0 unexplained diffs over this Mac's real Steam files; 16 divergences operator-accepted in `75-PARITY.md`. Live macOS UAT 8/8; rust-test.yml green on all three OSes. 35/35 plans; verification 7/7; review 0 critical / 8 warnings, all fixed (WR-02: the co-install delete guard now keeps the shared install dir when the scan skipped a sibling ACF; WR-01/WR-07: failed or unparseable reads resolve to `unknown`/installed, never to a destructive answer).

**Phase 61 (Unified macOS engine for all stores) complete 2026-11-07.** Every Windows game GameLib runs under Wine on macOS, from any store, gets one per-game Engine control (Automatic: CrossOver first, then the pinned Wine-Staging + DXVK build; or CrossOver, a pinned build, or a Wine Manager build), and the Phase 59 engine decision now lives outside `storeManagers/steam/` so non-Steam launches get the same trial-expiry check and fallback. 27/27 plans (7 gap closure); re-verification 22/22; review WR-01 (inconclusive pre-flight keeps the bottle's recorded engine, closed by 61-26 and quick 261107-v6q) and WR-02 (launch-deadline notice without focus theft, 61-27) fixed; live CrossOver UAT items 13/14 waived by the operator, covered by unit tests. Phase 65 is unblocked.

**Phase 68 (Versioned persisted stores and migrations) complete 2026-11-08.** Every persisted store declares a kind (`user-state`, `cache`, `tokenBearing`) and carries a schema version (`__internal__.gamelib.schemaVersion` for conf stores, `version: 'vN'` for settings files). Ordered migrations keyed by store and version run before first read in `src/backend/storeVersioning/` + `storeMigrations/`, beside the inherited `src/backend/migration/` runner. `migrateTrayIconVariant`/`migrateFocusRowSelection` are folded into settings/global v0->v1. Each migration writes a 0o600 pre-migration backup (newest 3 kept); a failed migration or a newer-version file leaves the file untouched and puts the store read-only, with one in-app notice per launch. Token-bearing files are 0o600 in 0o700 directories. 11/11 plans (68-11 gap closure: `atomicWritePrivate` no longer truncates the live file when the temp write fails, CR-01). Re-verification 49/49. Review: CR-01 resolved; WR-01..WR-05 advisory (WR-05: the rename-failure fallback leaks the temp file and can truncate on a double fault).

**Phase 66.4 (Backend module state long tail, the census-to-test flip, then the live smokes) complete 2026-11-14.** The long tail of module-level state moved into boot-owned runtimes (engine, Steam launch/install/bridge, GOG, Legendary, Nile, tools, store root, misc), and every derived path lives on `ctx.paths` (a new `'app-folder'` boot step; `pathShim` and `constants/paths.ts` are gone). The module-state census is now a zero-tolerance test and the `moduleState` ceiling is deleted. The Steam RunningAppID poller is a boot-owned, unref'd, stdin-EOF-stopped step. The live macOS smoke passed with a scripted orphan/exit checker. The Windows delta UAT passed: 5 pass, 1 blocked (no GOG game saves under Documents). It also found that Windows desktop shortcuts opened Documents and showed a folder icon, fixed in gap plans 24–25. Verification 9/9 passed. Post-phase drift on main (two Humble caches and a Steam constant) was cleared by quick 261114-1m4 before verification. Open follow-ups: the `backend-di-ceilings` jest.mock ratchet is red on main from later phases, and the macOS half of the poller check was never run (both are todos).

**Phase 66.3 (Backend module state to zero: shim, config, D-05 owners, static holders) complete 2026-11-12.** The Electron-shaped `src/backend/platform/` facade and `main_window.ts` are deleted; boot builds host services (an injected IPC registry every flow registration writes into, `openExternal`, dialogs, notifications, `appState`, `appInfo`, `pushFrontendMessage`, which now buffers pre-transport pushes instead of dropping them). Config is built only at boot (`createGlobalConfig`, `createGameConfigs`; the `GlobalConfig.get`/`GameConfig.get` statics are gone) and reaches consumers as slices. The D-05 process-wide owners (processGuards, online monitor, engine state, winetricks queue, sign-in probe, the Steam session cluster, the anonymous CM client, bridge helper registry, Steam bottle, `SteamUser`, Humble, SteamGridDB secrets) are boot-built instances, and the C-WR-2 static holders (`bindStores`, `bindBottleStores`, `bindHumbleStores`, `bindDxmtStores`, `bindSteamGridDbSecretDeps`) are deleted. Ceilings: moduleState 233→130 (127 long-tail sites + 3 sanctioned), jestMock down to 2102. 18/18 plans; verification 6/6 passed; review 0 critical / 5 warnings / 9 info across all 253 changed source files (C-WR-01: Linux `getSystemInfo` always throws on the GPU parse, pre-existing; the rest latent multi-instance hazards). Open: `SteamUser.logout()` never calls `resetSteamAuthTrigger()`. The long tail, census-to-test flip and the D-17 live macOS smoke are Phase 66.4 (`src/backend/process/README.md` › Hand-off to 66.4).

**Phase 66.2 (Every backend spawn through the process runner, then the `child_process` ban) complete 2026-11-11.** `src/backend/process/runner.ts` is the only backend module that imports `child_process`: engine tools, shims (known folders, `.lnk` write, nativeImage, openExternal), PATH/process/macArch utils, Steam probes, the download monitor and running poll (boot-built `steamProcesses`), wine discovery and `tools/` all go through `run`/`runSync`/`spawnLongLived`/`openDetached`. The ban is enforced at error level by ESLint `no-restricted-imports` (`child_process`, `node:child_process`, `execa`, `cross-spawn`, `shelljs`, `node-pty`), the depcruise rule `no-child-process-outside-runner` and the census (childProcess ceiling 28→1, then the ceiling deleted). 12/12 plans; verification 6/7, human items resolved 2026-11-11 (status passed); review 0 critical / 3 warnings, all fixed (WR-01 depcruise resolved-path arm, WR-02 testUtils no longer exempt, WR-03 wine selectors keyed by binary path; the persisted default name stays `wine` until re-synced). The Windows live gate passed 2026-11-11 on Windows 11 (all 8 converted spawn paths; `todos/completed/2026-11-10-66.2-windows-spawn-paths-live-gate.md`), and the win32 known-folder sync fallback is carried to 66.3 (`todos/pending/2026-11-11-66.3-win32-known-folder-sync-fallback.md`).

**Phase 66.1 (Backend DI: stores, store managers, flow registrations and launcher) complete 2026-11-10.** Nothing in the backend is constructed at import time any more: the 16 `*/stores.ts` modules and `key_value_stores.ts` are `createXStores` factories built once at boot against a per-boot `createStoreRegistry`; `createStoreManagers` builds the five library/game managers and `createLauncher` the launcher at boot, and every consumer receives narrow slices (`libraryManagerMap`, `storeLaunchHooks`, `trackedChildren.ts`, `longLivedChildren.ts`, `utils.getGame`/`handleExit` and all transitional `legacy*` facades are deleted). `callRunner`/`runWineCommand`/scripts/the gamescope probe run through the 66 process runner (pinned first by characterization tests), `spawnAsync` and the quit handler are runner services, comet and the Steam bridge helper are `spawnLongLived` children, and a stop/cancel the runner itself issued reads as a cancellation (`killedByUs`). Ceilings: moduleState 292→251 (234 before the review re-baselined the census to count `static` holders), childProcess 32→28, jestMock 2582→2402. 37 plans (28 planned + 9 inserted cleanup plans 22b–22i); review 1 critical (boot system-info probes) + 16 warnings fixed, A-WR-3 (utils' private spawnAsync) handed to 66.2; verification passed; live macOS check 7/8 (Wine tools hidden on CrossOver bottles is pre-existing, quick task next).

**Phase 66 (Backend dependency injection, step 1 of the 66–66.3 split) complete 2026-11-10.** `src/backend/process/` is a dependency-free leaf (depcruise `runner-is-a-leaf`): an injected clock (unref'd by default), one process runner (`run`/`spawnLongLived`/`runSync`/`openDetached` with per-instance tracked and long-lived registries) and `AppContext` via `createAppContext`. `meta/backendDiCeilings.cjs` is a sharded shrink-only ratchet over backend module state, `child_process` imports and `jest.mock(` (now 292 / 32 / 2582), wired into pre-push and CI, with three decision-sanctioned entries (runner, logger sink, boot entry) and no Rust-overlap exemptions. Tests get `scriptedRunner`, `realRunner` on `createFakeHomeProfile()`, `fakeClock`, `captureLog` and `createTestContext`. `bootstrap.ts` boots as 27 ordered named steps via `bootSidecar(ctx)` with the 16 once-guards and `i18nReady` deleted; a second boot throws (D-08), and every boot-re-entering sidecar test now uses one `bootFresh()` per case. 9/9 plans; verification 6/6; review 0 critical / 7 warnings advisory (WR-01 `run()` can hang after a timeout kill; WR-04 a shard edit can raise the ratchet), open in `66-REVIEW.md`. 66.1–66.3 carry the store-manager/launcher migration, the `child_process` ban and module state to zero.

**Phase 72 (Renderer trust boundary and process hardening) complete 2026-11-08.** Renderer open channels are strict: `openExternalUrl` is URL-only and `openFolder` opens only an existing non-bundle directory (bundles, files and executables are revealed), enforced first in the sidecar (`openPolicy.ts`) and authoritatively in Rust (`shell_open.rs`) against one shared fixture; the renderer `removeFolder` channel, the 14 dead `ipc_handler.ts` modules and the plaintext Steam token path are gone; the main-window capability drops `opener:default`/`updater:default`/`shell:allow-execute` and `withGlobalTauri` is off. A fatal sidecar fault now exits and the shell shows a Restart/Quit dialog (never on a normal quit); quit kills tracked child PIDs instead of name patterns, and on Windows a kill-on-close Job Object reaps the sidecar tree. CI gained a Linux compile+test leg, `audit.yml` (cargo-deny advisories, `pnpm audit` high) and security-only Dependabot. Verification 13/13 code truths, human_needed: Windows reaping UAT, the 72-12 Windows CI compile and packaged-build Restart stay open in `72-HUMAN-UAT.md`; review WR-01 (orphaned children after a fatal sidecar exit) is being fixed in a quick task.

**Phase 65 (Steam store manager decomposition, continued) complete 2026-11-08.** Every file under `src/backend/storeManagers/steam/` is now at or below the 1,000-line ceiling (largest: `depot/downloadFiles.ts` at 996), enforced by the `steam-line-ceiling` gate with an empty allowlist. The ten oversized files (library.ts 4,400 → `library/` with 15 modules; bottle.ts → five siblings; gameInstall, user, games, gameBridgeLaunch, helperProcess, shimGenerate, runnerClone, stageDrmBottle) were split into 42 modules by pure moves plus a few named lifts; the SteamGame lift stubs are gone (65-13 removed 5, quick 261108-ca6 the other 10). The D-19 cycle census changed by user decision from a raw edge count (321 → 482) to "no module outside the pre-phase cycle set joins a cycle", which holds. 20/20 plans; verification 6/6; live macOS smoke runs 1 and 2 passed 5/5; steam suite 4,389 tests, no new failures. Code review: no production defects; the new line-ceiling gate itself has one critical hole (an allowlist entry ≤1,000 exempts its file at any size, CR-01) plus 2 warnings, open in `65-REVIEW.md`.

**Phase 63 (Rust migration pattern and executable scanners) complete 2026-11-07.** The executable scanners now run in Rust. These are the PE section/SteamStub, Steam DRM/CEG marker, imported-DLL, delay-import and steam_api import-closure scanners, plus path containment and the winemac Metal-export check. The code is in the Tauri-free `gamelib-scan` crate. The sidecar reaches it through six `RUST_SCAN_*` rustInvoke channels, sending paths and never bytes, and headless scripts use `gamelib-scan-cli`. objdump is no longer used and the TS scanners are deleted. A deletion gate (`scannerPortComplete.test.ts`) keeps them out. The reusable recipe is in `src-tauri/crates/README.md`: the parity harness, a per-scanner flag, and a live gate before deletion. On 103 real exes, 394 DLLs and 2 Wine bundles, Rust and TS agreed everywhere except 4 Watcom-linked Fallout PEs, where Rust follows the PE loader rule and the user accepted the difference. Live gate: 7/8 pass. The user accepted item 6 (DXMT boot caller) as blocked, because the installed Wine-11.21 cannot produce a -DXMT copy. Verification passed 9/9. Code review: 0 blockers and 3 advisory warnings: the native imports reader is stricter on malformed descriptors, the census swallows a missing CLI binary, and `\\?\UNC` display paths come back relative.

</details>

<details>
<summary>Current State as it stood before the v0.9 close (v0.8 entry and per-phase v0.9 notes)</summary>

**Shipped: v0.8 Tauri Shell — 2026-10-16** (`package.json` 0.8.0). GameLib now runs on a Rust/Tauri v2 shell with a headless Node sidecar; the Electron build was removed in Phase 35 (2026-09-01). The milestone covered Phases 27–50: the incremental IPC port, cross-platform packaging with a fork-pointed update feed, embedded login and store webviews, the card-tab navigation and library-filter redesign, Steam install-time bottle parity, Humble key identity and the unified keys screen, the native Winetricks UI, and cross-store signed-out/offline mode. See `MILESTONES.md` for the entry and `milestones/v0.8-*` for the archives.

**The v0.8 close was an override closeout, not a verified one.** 26 of 45 phases were not both complete and verified; 429 open planning artifacts were acknowledged (not resolved) and 140 evidence-table rows in five archived ledgers stay open in `audit-open`. The full disclosure is in `STATE.md › Deferred Items`.

**Phase 52 (bridge-backed steamclient.dll for SteamStub titles) complete 2026-10-25 against an amended done-when.** The forwarder reaches the native bridge (HELLO), and GameLib shows an honest in-app notice when the stub rejects the launch, with no `steam://run` fallback. Verification passed 7/7. The original goal, Grim Dawn reaching its main menu, was not met; it is deferred to the static-RE decision todo. Bridge-verified is not claimed.

**Phase 55 (Steam bridge callback delivery for the web-API auth ticket) complete 2026-10-26.** `GetAuthTicketForWebApi` is forwarded to Mac Steam; the helper queues callback 168 via manual dispatch and serves it on CONTROL slot 6; the shim records `RegisterCallback` registrations and dispatches from `RunCallbacks` using the measured MSVC `Run(void*)` slot (x64 + x86 measured; x86 dispatch not yet executed live). Live gate PASS: Abiotic Factor (427410) reaches an interactive main menu with an EOS Connect login (item-4 literal pinned by operator decision post-run). Verification passed; code review 0 critical / 5 warning.

**Phase 54 (no authenticated Steam logon at launch, browse or Play) complete 2026-10-28.** Launch shows the cached library; public app data comes from an anonymous CM session; Refresh, sign-in and installs log on through one gated entry point that, on macOS, takes Mac Steam offline around the logon and back online afterwards (a guided Go Offline dialog when Steam refuses, e.g. with a game running). An owed-goonline marker repairs Steam at quit, shell loss or the next boot if GameLib dies mid-wrap. Mac live gate PASS 13/13, re-run on the post-review-fix build (items 5-13 pass; an item-11 slow-logon shutdown race found and fixed in `95a89d8d3`). Verification passed 6/6; code review 1 critical / 9 warning, all fixed. A no-logon Refresh (MobileApp token + Web API) was considered and deferred by the user.

**Phase 56 (bridge steamclient layer — DRM mode for SteamStub titles) complete 2026-10-29.** SteamStub-wrapped titles launch through the native Mac Steam bridge with no Windows Steam client: Valve's genuine `steamclient64.dll` is fetched from the CDN onto the user's machine (now at install time), its exports trampolined to `lsteamclient` in a cloned CrossOver runner, and the game's own `steam_api` runs. Third live gate PASS: Grim Dawn (219990) reached its menu on the first Play of a fresh bottle with only Mac Steam running and is bridge-verified on a game-originated `GetSteamID` call; Raft and Ranch Simulator also verified; the stage session's timeout → kill → retry path was proven live with a forced 300 ms timeout. Verification passed 2/2 after three gap-closure rounds (34 plans). Code review 0 critical / 3 warning (stale card status when no progress was sent, ineffective `unref()` on stage listing children, inconsistent exe containment policy) left advisory. CEG titles stay out of scope.

**Phase 57 (opt-in known-fix sharing via relay) complete 2026-11-02.** A new macOS-only General setting, **Share detected game fixes** (off by default), sends a detected 32-bit Mac build, Steam CEG DRM, or a wrong curated 32-bit entry (appId, key, add/remove, GameLib version; no user id, title, paths or logs) to a Cloudflare Worker relay at `gamelib-fix-relay.gamelib.workers.dev`. The relay validates a strict payload, rate-limits per hashed IP (IPv6 by /64) and a daily creation cap, looks the title up from Steam, and opens one PR per appId on `grayson-mitchell/known-fixes` with a seed-style `notes.<key>`; an operator-closed PR suppresses that report. Live gate PASS 5/5 (Dungeons of Dredmor → known-fixes PR #1; reinstall sent nothing; toggle off sent nothing). Fixed along the way: the Mach-O check probed the first `Contents/MacOS` entry instead of `CFBundleExecutable`. Verification passed 6/6; code review 3 critical / 10 warning, criticals and five warnings fixed and redeployed, WR-04/05/06/09/10 left advisory.

**Phase 58 (Steam bridge multiplayer) complete 2026-11-01.** A multiplayer title run through the macOS native bridge can host and join an online session with a second Steam account in both bridge modes. TCP shim mode (Schedule I: Free Sample) passed its live re-gate in both directions: the Mac hosts and invites from GameLib's friend-picker raised over the fullscreen game, and the Mac joins a PC host from a Mac Steam invite. DRM mode (Raft) passed in both directions. The native helper now serves concurrent connections from one `poll()` loop. Follow-ups: review WR-01 (the picker stops opening after 16 '+' presses per session) and WR-02..05, and the unnamed callback 1298 on the join path.

**Phase 59 (Steam engine fallback when CrossOver is unavailable) complete 2026-11-03.** A Windows Steam title on the macOS native bridge still launches when CrossOver is missing, its trial has expired for that bottle, or it is broken. GameLib falls back to one pinned Wine-Staging + DXVK build that it installs and manages itself, in the game's existing bridge bottle. CrossOver stays first choice. Every CrossOver launch first runs `--demo-status`, retried once on a transient failure, and CrossOver launches always run under a timeout. A switch back to CrossOver strictly restores the bottle's DXVK state. Re-verification 6 found 13/13 roadmap truths after six gap-closure rounds (53 plans), and re-UAT 6 passed live. Follow-ups: review WR-01 (the strict restore's "already absent" tolerance reads truncated output), the joined-second-Play single flight (old WR-03), and ten jest suites that were already failing on main before round 6.

**Phase 60 (Steam overlay in bridged games on macOS) complete 2026-11-04.** Pressing Shift+Tab in a game GameLib launches through the macOS bridge opens Mac Steam's own overlay, drawn correctly and accepting clicks. GameLib injects the user's `steamloader.dylib` and `gameoverlayrenderer.dylib` through `CX_ENV` on a re-signed CrossOver clone, or through env on the Wine-Staging fallback. A vendored copy of NotProton's GPLv3 `overlay_shim.m` fixes 10-bit and Metal 4 layers. The G1 gameplay-input gap was closed from live evidence. The 60-18 experiment returned X-RELEASE+BLOCK, so GameLib's own `overlay_input.dylib` releases winemac's 1x1 cursor confinement and blocks game input while the overlay is open, then replays the capture on close. The open/close signal is Mac Steam's callback 331, relayed from the bridge helper as a Darwin notification. Live re-gate PASS 8/8 (items 10–17: Schedule I, The Planet Crafter, Manor Lords, Grim Dawn DRM, settings, the in-app notice, and Staging with and without the fix). Verification passed 6/6 after gap closure (20 plans). Code review: 0 critical / 6 warning, left advisory. Follow-ups: WR-01 (a missed overlay close leaves game input blocked, because production has no safety timeout), WR-02 (the probe and fix loaded together break the fix), the toast polish todo, and the tests-scope lint ceiling breach (665 > 661) that predates the gap run.

**Earlier milestones:** v0.1 Steam Platform (shipped 2026-06-29, archived), v0.2 Polish, v0.3 Humble Bundle, v0.4 Compatibility Data, v0.5 macOS Compat Runtime, v0.6 Store Search (all recorded shipped in `MILESTONES.md`, never archived — their phase directories 5–26 stay under `.planning/phases/`), and v0.7 Steam Native Install (never formally closed — Phase 23 gaps G-23-01/G-23-02 open).

</details>

## Current Milestone: v0.11 Node Sidecar Retirement

**Status:** Planned 2026-11-17 alongside v0.10; current since the v0.10 close (2026-11-20). Phase numbering starts at 82; Phase 82 has its context captured. Requirements: `REQUIREMENTS-v0.11.md`.

**Goal:** GameLib runs with no Node at runtime. Every remaining `src/backend` subsystem moves to Rust one slice at a time, and then the SEA sidecar and the stdio JSON-RPC bridge are deleted.

**Target features:**
- **Steam library state in Rust:** `libraryState`, `gameSession` and the update-detection cache (deferred from Phase 80). This ends the Phase 80 TS state-event handler and the `polls=ts` fallback.
- **The Steam bridge in Rust:** bridge install routing (the rest of `bridgeInstallState.ts`, deferred from Phase 80) and the remaining ~18k lines of bridge TypeScript, plus the TS depot path.
- **Epic, GOG and Amazon managers in Rust:** legendary, gogdl and nile stay bundled external binaries, and Rust spawns them, parses their output and owns their state.
- **Remaining services in Rust:** Humble, engine/wine/tools/CrossOver index, the download manager, shortcuts, wiki game info, sign-in probes and the other backend services.
- **Backend foundations in Rust:** stores and config, versioned store migrations, and the logger.
- **Sidecar deletion:** the SEA build, the sidecar process and its JSON-RPC bridge, and the Node runtime are removed from the macOS, Windows and Linux packages.

**Constraints:**
- Each slice deletes its TypeScript. A dual path may live only for a bounded fallback window.
- Stateful behaviour is ported with parity replay, as in Phases 79 and 80.
- The renderer's IPC contract is unchanged, so slices are invisible to the UI.
- Node stays only as build tooling (Vite, pnpm, jest for the renderer).

<details>
<summary>Milestone v0.10 Foundations as written at its start (shipped 2026-11-20)</summary>

**Goal:** Put the backend and shell on solid foundations, move more of the Steam stack into Rust, and clear the v0.9 audit debt.

**Started:** 2026-11-12. Adopts retroactively the unassigned Phases 61–73, which ran between the v0.9 close and this milestone's start (11 of them complete); phase numbering continues, so new phases start at 76.

**Target features:**
- **Already done (61–63, 65–68, 71–73):** unified macOS engine, module boundaries, the Rust migration pattern, Steam store manager decomposition, backend dependency injection (66–66.3), IPC schema validation, versioned persisted stores, Rust shell decomposition, renderer trust boundary, and the Rust depot pipeline.
- **Finish in flight:** 69 (GlobalStateV2; 3 human UAT items pending). 66.4 (backend module state long tail, census-to-test flip, live smokes) completed 2026-11-14.
- **Not started:** 64 (theme editor UI), 70 (split GameInfo into shared and per-store shapes), 74 (Steam game updates), 75 (Steam local file formats in Rust).
- **Phase 47:** store search on IsThereAnyDeal instead of CheapShark. All three ITAD gates closed 2026-11-12; embedded key + hard caching, no proxy.
- **v0.9 audit debt (new phases):** S9 (a DRM-mode launch runs over a bottle the fallback engine initialised); 57 WR-09 (relay reads an unbounded body without `Content-Length`); 56 WR-02 (execFile handle holds sidecar exit up to 3 s); 60 WR-01 (missed overlay close leaves game input blocked); stale 52/53/58 verification and UAT records; the `macArchKnownFixRouting` failure and the three pre-existing failing sidecar suites.

**Not in this milestone:** the 26 unverified v0.8 phases, Phase 34.7, Phase 23 gaps G-23-01/G-23-02, unsigned Windows releases, the blank-render todo, `audit-open` hygiene, and backlog Phase 999.2.

<details>
<summary>Next Milestone Goals candidates as written at the v0.9 close</summary>

- **Unassigned phase 64** (0 plans): a UI to edit themes. Phase 61 (unified macOS engine for all stores) is complete. Phases 62 (module boundaries and decomposition) and 63 (Rust migration pattern and executable scanners) are complete.
- **v0.9 tech debt the audit ranks highest:** S9 (call `prepareBottleForEngine` in the DRM branch, or refuse); 57 WR-09 (the network-facing relay reads an unbounded body when `Content-Length` is missing); 56 WR-02 (an execFile handle holds the sidecar exit up to 3 s); 60 WR-01 (a missed overlay close leaves game input blocked); stale 52/53/58 verification and UAT records; the `macArchKnownFixRouting` failure and the three pre-existing failing sidecar suites.
- **Carried from v0.8:** the 26 unverified v0.8 phases, Phase 47 (IsThereAnyDeal search), Phase 34.7 (Epic device-auth), Phase 23 gaps G-23-01/G-23-02, unsigned Windows releases, and the blank-render-on-one-launch-in-four todo.
- **Planning hygiene:** an acknowledge writer (or scanner change) so `audit-open` stops resurfacing deferred items. The 738 quick tasks with an unreadable SUMMARY status are the bulk of them.

</details>

<details>
<summary>Next Milestone Goals as written at the v0.8 close</summary>

Not yet defined — run `/gsd-new-milestone`. Candidates carried out of v0.8, in no decided order:

- **Verification debt**: the 26 unverified v0.8 phases (Phase 27 has no VERIFICATION.md; 28/30/32/33/34/34.13/35 `human_needed`; 50 `gaps_found` on the G-50-16 timeout banner), the owed macOS re-runs (Phase 45 Winetricks live gate FAILED 2026-10-10; Phase 50 UAT Item 16), and the still-unstarted Phase 9 Quality Gate.
- **Phase 47** (CheapShark → IsThereAnyDeal store search migration) and **Phase 34.7** (Epic device-auth, on hold) — both carried forward unplanned.
- **Phase 23 gaps** G-23-01 (blocked depot key aborts the install) and G-23-02 — the open v0.7 items.
- **Windows releases ship unsigned** (no certificate enrolled; parked 2026-10-08) and the packaged app's blank-render-on-one-launch-in-four todo.
- The 140 un-markable table rows: either a gsd-core scanner change or a decision to restructure the five ledgers.

</details>

</details>

## Requirements

### Validated

- ✓ Add and manage a Steam account in Manage Accounts (QR + credentials/SteamGuard) — v0.1
- ✓ Browse the full Steam library from within GameLib — v0.1
- ✓ Steam games appear alongside Epic/GOG/Amazon in the library view — v0.1
- ✓ Install Steam games from GameLib (via `steam://`) — v0.1
- ✓ Launch Steam games from GameLib (via `steam://rungameid`, Proton delegated) — v0.1
- ✓ Uninstall Steam games from GameLib — v0.1
- ✓ Steam install state, playtime, and store metadata in the library — v0.1
- ✓ GameLib branding (Heroic → GameLib) — v0.1
- ✓ macOS menu-bar tooltip reads "GameLib" (BUG-001) — v0.2 Phase 5
- ✓ GameLib release notes on the version link, linking to the upstream Heroic release (ENH-003) — v0.2 Phase 5
- ✓ Updated README (ENH-007) — v0.2 Phase 5
- ✓ Residual backend "Heroic" log/dialog strings → GameLib — v0.2 Phase 5
- ✓ "Playing" status badge during a Steam session (GAME-05) — v0.2 Phase 6
- ✓ Real install size in the download-manager queue (LIB-06, replaces `'?? MB'`) — v0.2 Phase 6
- ✓ Playtime visible for Steam games (LIB-05, met via game-details page per D-01; grid-tile display descoped) — v0.2 Phase 6
- ✓ Delisted Steam games wired into the frontend availability path so the "non-available" filter works (LIB-07) — v0.2 Phase 08.1
- ✓ Delisted game renders a greyed "Game no longer available" tile with install disabled (LIB-08) — v0.2 Phase 08.1
- ✓ Tri-state Hidden / Non-available Library filters with "only-show" modes (LIB-09) — v0.2 Phase 08.1
- ✓ Humble Bundle account connect/disconnect from Manage Accounts via embedded WebView login, encrypted session persistence + expiry reconnect (HACCT-01/02/03) — v0.3 Phase 10
- ✓ Humble C5 adapter boundary empirically validated against the live API (axios transport; gamekeys + order-detail + steam_app_id schema PASS; identity endpoint 404 → advisory) — v0.3 Phase 10
- ✓ Humble key inventory synced + classified into the 5-state model with fail-soft caching and a read-only Humble Keys page (HSYNC-01/02/03/04; live UAT on a real 25-gamekey account) — v0.3 Phase 11
- ✓ Humble keys cross-referenced against Steam ownership (exact AppID + 85% fuzzy fallback with DLC guard), owned-badges with fuzzy-only user override, and redeemed matched keys annotated with Humble origin on the Steam game-details page (HDEDUP-01/02; human-verified in live app) — v0.3 Phase 12
- ✓ Steam as a browsable storefront in the Stores tab; Steam games in Console mode (ENH-002, ENH-006) — v0.2 Phase 8
- ✓ Supported platforms and a macOS compatibility rating in game details (ENH-004, ENH-005; AppleGamingWiki source later replaced by CodeWeavers) — v0.2 Phase 7, v0.4 Phase 16
- ✓ Keys-waiting / giftable-spares views, guided claim flow, store overlay badges and expiration alerts (HVIEW/HCLAIM/HSTORE-01) — v0.3 Phases 13–15
- ✓ Windows-only Steam games run on macOS through a GameLib-managed CrossOver/Wine bottle; 32-bit detection and routing; offline CrossOver compatibility index with medal badges — v0.5 Phases 17–19
- ✓ Aggregated store search with owned-badges — v0.6 Phase 20
- ✓ In-process Steam depot download with real progress, StateFlags=4 full-ownership installs, a macOS native steam_api bridge, multi-host CDN fan-out, and in-app Steam key redemption — v0.7 Phases 21, 23–26 (milestone never formally closed; G-23-01/G-23-02 open)
- ✓ Rust/Tauri v2 shell + Node sidecar with real OS-keyring token storage; every IPC channel re-plumbed; Electron build removed — v0.8 Phases 27–35
- ✓ Windows/Linux/macOS packaging with signing, notarization and a fork-pointed auto-update feed; arm64-only macOS runners; onedir Python runners — v0.8 Phases 34, 34.9, 34.16, 34.18
- ✓ Embedded login webview with cookie read and macOS modal attachment; in-app store/wiki browsing; Rust-managed WKWebView for the Epic store — v0.8 Phases 34.4.1, 34.4.2, 40, 50
- ✓ Card-tab navigation replacing the sidebar; library filter panel; onboarding tour re-anchored; focus row — v0.8 Phases 34.10–34.12, 48
- ✓ Steam install-time wine/bottle form at GOG parity; platform-row depot signal and sync integrity; login-to-Steam crossfade; depot-decode / false-delisted defect cluster — v0.8 Phases 34.13–34.15, 36, 37
- ✓ Evidenced Humble key platform identity; unified Humble Keys screen — v0.8 Phases 42, 43
- ✓ Native in-app Winetricks UI (live gate re-run owed); Windows single-instance guard + `gamelib://` deep link; cross-store signed-out/offline mode — v0.8 Phases 45, 46, 49
- ✓ Native Steam bridge widened to most Windows-only titles on macOS: more interface proxies, scan-derived eligibility, modern-SDK exports and the flat API — v0.9 Phases 51, 53
- ✓ SteamStub/DRM-wrapped titles run through the bridge with no Windows Steam client (genuine Valve `steamclient64.dll` from the CDN, trampolined to `lsteamclient`) — v0.9 Phases 52, 56
- ✓ No authenticated Steam logon at launch, browse or Play; Mac Steam Friends stays signed in — v0.9 Phase 54
- ✓ Web-API auth-ticket callback delivery and bridge multiplayer (host/join in both bridge modes) — v0.9 Phases 55, 58
- ✓ Opt-in sharing of detected known fixes through a relay to the known-fixes repo — v0.9 Phase 57
- ✓ Steam engine fallback (pinned Wine-Staging + DXVK) when CrossOver is unavailable — v0.9 Phase 59
- ✓ Mac Steam's Shift+Tab overlay in bridged games — v0.9 Phase 60
- ✓ One per-game Engine control for Windows games from every store on macOS — v0.10 Phase 61
- ✓ No backend module-level mutable state: boot-built DI, one process runner and the `child_process` ban, zero-tolerance census (ARCH-01) — v0.10 Phases 62, 66–66.4
- ✓ Schema validation at the sidecar IPC boundary; versioned persisted stores with migrations — v0.10 Phases 67, 68
- ✓ One frontend state system (GlobalStateV2) and a shared `GameInfo` core with per-store shapes (ARCH-02, ARCH-03) — v0.10 Phases 69, 70
- ✓ Renderer trust boundary and process hardening (Windows reaping UAT passed) — v0.10 Phase 72
- ✓ Steam stack in Rust: executable scanners, depot pipeline, local file formats (STEAM-03), CM client replacing steam-user/steam-session, install/uninstall/update polls — v0.10 Phases 63, 73, 75, 79, 80
- ✓ Steam game updates: "Update available" and updating bridge and Steam-registered games (STEAM-01, STEAM-02) — v0.10 Phase 74
- ✓ Theme gallery with previews; duplicate and edit custom themes (THEME-01, THEME-02) — v0.10 Phase 64
- ✓ Store search on IsThereAnyDeal in the user's currency, owned badge, cached price on rate limit (PRICE-01..03) — v0.10 Phase 47
- ✓ v0.9 audit debt cleared: DRM-mode bottle engine (S9), relay body bound, sidecar exit, overlay input release, 52/53/58 records, failing suites (DEBT-01..06) — v0.10 Phases 76–78
- ✓ Restart-on-Play replaces the Steam restart hold for unadopted depot installs (1026 waiting edge unverified live) — v0.10 Phase 81
- ✓ Steam library state, game sessions and update detection live in one Rust owner (`gamelib-steamlib`); the sidecar library is a read-only mirror and the Phase 80 TS poll-event handler, ack/outbox and `polls=ts` path are gone (STM-01; live checks carried to the Phase 90.2 gate) — v0.11 Phase 89
- ✓ Humble key handling (sync, claim, redeem, reveal) and desktop/Steam shortcuts run from Rust (`gamelib-humble`, `gamelib-shortcuts`); an unusable Humble session surfaces as expired with a Reconnect prompt instead of an empty library (SVC-04, SVC-05) — v0.11 Phase 94

### Active

- [ ] Formal Nyquist validation pass for shipped phases (Phase 9 Quality Gate — never started)
- [ ] Verification of the 26 v0.8 phases closed without a passed VERIFICATION.md (see Next Milestone Goals)
- [ ] Epic device-auth single sign-in path (Phase 34.7 — on hold)
- [ ] Phase 23 G-23-01 / G-23-02 (blocked depot key; resumed-install progress never reaches 100%)
- [ ] v0.10 follow-ups: Phase 81 1026 waiting-edge live check; 74 WR-01/WR-02 and 72 WR-01 decisions; review warnings open in 65/66/70/76/80; Nyquist validation for 11 phases (see `milestones/v0.10-MILESTONE-AUDIT.md`)
- [ ] No Node at runtime: every remaining `src/backend` subsystem ported to Rust and the SEA sidecar deleted — v0.11

### Future

- [ ] Linux compatibility rating overlay on game art via ProtonDB (follow-up to ENH-005)
- [ ] Copy-to-clipboard on the API key field (ENH-001 — deferred, dropped from v0.2)

### Out of Scope

- Other new platforms (Ubisoft Connect, itch.io, Xbox) — Steam first, others later
- Replacing Steam client functionality (friends, community, overlay) — launcher use only. v0.9 Phase 60 does not contradict this: it surfaces Mac Steam's own overlay in bridged games and reimplements none of it
- Humble in-app checkout / purchasing — store surface is read-only + deep-links (v0.3)
- One-click activation for non-Steam Humble key types (Epic/Ubisoft/GOG/…) — link out instead (v0.3)
- Automated/unattended bulk redemption of Humble keys — user-initiated + throttled only (v0.3)
- Managing DRM-free Humble downloads (Humble-hosted installers) — key-focused for now, later phase (v0.3)

## Context

- **Origin**: forked from Heroic Games Launcher v2.22.0 (https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher); no longer tracks upstream (see Constraints)
- **Architecture** (since v0.8): Rust/Tauri v2 shell (`src-tauri/`) + headless Node sidecar built as a SEA (`meta/buildSidecarSea.ts`) over stdio JSON-RPC + React/TypeScript renderer; store managers in `src/backend/storeManagers/` (gog, legendary/Epic, nile/Amazon, steam, humble, sideload). The Electron build was removed in Phase 35.
- **State at v0.10 close (2026-11-20)**: 3,423 commits over 14 days since the v0.9 tag; 3,279 files changed (+400,691 / −156,377). Rust crates in `src-tauri/crates/`: gamelib-scan, -depot, -steamfiles, -steamcm, -steampoll (each with a CLI) and gamelib-i18n. Node still runs as the SEA sidecar; v0.11 retires it.
- **State at v0.9 close (2026-11-06)**: 2,456 commits over 21 days since the v0.8 tag; 1,299 files changed outside `.planning/` (+342,931 / −27,737). The macOS Steam path is now the native bridge in per-game bottles, with CrossOver first and a pinned Wine-Staging + DXVK fallback. The audit's test-health notes (`macArchKnownFixRouting`, three pre-existing failing sidecar suites) are unverified.
- **State at v0.8 close (2026-10-16)**: 6,240 commits in the milestone over 88 days; jest suites green at zero headroom on the lint ceilings; `pnpm i18n` emits zero warnings across 43 offered locales; 140 evidence-table rows in five archived ledgers remain open in `audit-open` by tool limitation.
- **Existing Steam touchpoints**: `steamgrid` (artwork fetching), `shortcuts/nonesteamgame` (add non-Steam games to Steam), Steam Deck detection — none of these are a Steam store manager
- **Why a fork**: Heroic maintainers are explicitly anti-Steam and will not merge Steam support upstream
- **Target audience**: Public distribution — gamers who want one unified launcher

## Constraints

- **Tech stack**: React + TypeScript on a Rust/Tauri shell. **GameLib is an independent project, not a fork tracking Heroic — upstream mergeability is not a constraint.** The constraint originally read "must remain Electron + React + TypeScript to stay mergeable with Heroic upstream improvements". Its Electron half was marked superseded on 2026-08-02 when the v0.8 Tauri rearchitecture (phases 27–35) knowingly traded that mergeability away; **the constraint is retired in full as of 2026-08-07 by operator decision** — GameLib has diverged far enough that "a fork tracking upstream" no longer describes it. **Standing instruction:** do not raise deviation from upstream Heroic, broken mergeability, or harder re-porting of upstream changes as a concern, caveat, or trade-off in planning, review, or ad-hoc work — judge changes on GameLib's own merits. Deliberately borrowing an upstream fix is still fine; it is the *deviation warning* that is retired. This is recorded at length because the constraint previously sat unamended while nine phases of work contradicted it, and it repeatedly resurfaced as a false alarm.
- **Compatibility**: Linux, macOS, Windows (same as Heroic)
- **Steam auth**: RESOLVED in v0.1 with `steam-session` + `steam-user`; replaced in Phase 79 by the in-repo Rust `gamelib-steamcm` crate (steam-vent CM client + Web API `IAuthenticationService` sign-in). Steamworks SDK and browser-OpenID approaches rejected (see research).

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Fork Heroic (not build from scratch) | Heroic already solves multi-store UI, download manager, game config, Linux/Wine — no need to rebuild | ✓ Good — Steam slotted into existing Runner/storeManager patterns cleanly |
| **Port to Tauri v2** (Rust shell + Rust seam + Node sidecar) — v0.8, phases 27–35 | Three reasons, recorded 2026-08-02 because none were written down and the absence kept re-opening the question: (1) **Learning** — going through a real end-to-end port is itself a goal, so difficulty is part of the value rather than only a cost; (2) **Architecture** — a cleaner shell/backend separation than Electron's main/renderer split; (3) **Ownership** — GameLib has diverged far enough from Heroic v2.22.0 that "a fork tracking upstream" no longer describes it, which is also what makes the mergeability constraint above worth less than it was when written. **Accepted cost, stated explicitly:** upstream Heroic changes are Electron-shaped and must be re-ported through the sidecar seam by hand, permanently. | ✓ **Shipped in v0.8 (2026-10-16)** — the port completed and the Electron build was removed in Phase 35 (2026-09-01); the cutover was verified against a genuine release artifact. ⚠️ Revisit the verification half: the milestone closed as an override with 26 of 45 phases lacking a passed VERIFICATION.md. Earlier note (2026-08-02): **121 of 201 IPC channels** ported. Porting is fast (28 → 121 in ~8 days); **verification is the cost driver**. All 8 WKWebView-vs-Chromium divergences found so far were found by a human driving the UI, none by the ~3,500-test suite (see memory `live-gate-beats-green-suite-three-times`). Phase 34.5's live gate has failed twice and carries 10 open untested items. |
| Steam store manager follows existing pattern | `src/backend/storeManagers/` pattern is clean; new `steam/` directory keeps parity with gog/legendary/nile | ✓ Good — `satisfies Record<Runner, LibraryManager>` made it first-class |
| Start with Manage Accounts | Account auth is the prerequisite for everything else; unblocks library, install, launch | ✓ Good — auth-first sequencing held |
| `steam-session` + `steam-user` for auth/library | Pure-JS, no native rebuild; handles QR/credentials/SteamGuard + owned-apps | Superseded in Phase 79: replaced by the Rust `gamelib-steamcm` crate (steam-vent); both packages deleted |
| Delegate install/launch/uninstall to `steam://` | Steam client is a valid assumption for this audience; honors Steam's own Proton/launch options | ✓ Good — fire-and-forget; ACF poller owns real status |
| ACF poller owns Steam operation status | `steam://` returns immediately; appmanifest StateFlags reflect real install/uninstall state | ✓ Good — fixed the premature-notification badge flash |
| D-30 amended (Phase 14 UAT): server truth = revealed-ness + expiry only | Humble's reveal endpoint is `/humbler/redeemkey` and populating `redeemed_key_val` means REVEALED, not Steam-activated; Humble cannot know Steam activation. REDEEMED is a local-only, always-undoable overlay from Mark-as-redeemed. Expiry → UNREDEEMABLE precedence (D-30) is unchanged. | ✓ Fixed UAT test 2 (CR-01) + test 3 (WR-02) at their shared root cause; deleted the locallyRedeemedPending / WR-02 keep-visible / server_confirmed_ack compensation machinery. |
| **Focus row replaces the Settings `Library Top Section` dropdown** (Phase 48, 2026-10-09) | One persisted `{kind,value}` pick from the Games tier-2 panel renders a horizontal strip above the grid; `Recent Games to Show` removed and the row sized by what fits. Mid-phase operator rulings amended the SPEC: strip cards match the grid's column width (not a fixed 156px), the controller-mode card keeps its mouse-mode geometry globally, hover wears the console-style ring, and controller mode keeps hiding the card's hover-action buttons (pre-existing upstream behaviour, ruled intended). Four live-gate rounds (macOS WebKit numeric, Windows controller by eye) closed 12 gaps. | ✓ Good — 12/12 UAT, verification 10/10, 64 threats closed; the one-ring and width-parity invariants now have WebKit-measured numbers |
| **One consolidated sign-in notice across five stores, probed once at boot** (Phase 49, 2026-10-09) | A bounded 45 s parallel probe pass after READY classifies Epic/GOG/Amazon from real runner output, Steam/Humble from keyring presence, and latches only a proven `expired` per store; one pure selector (`resolveSignInState`: latched flag beats a missing session, `unknown` never surfaces) drives both the Library rows and the five Manage Accounts tiles; not-connected rows are dismissible and persisted, expired rows are not; Epic launches `--offline` when expired. The macOS live gate ran 9 launches on real accounts: runner strings A1/A2 confirmed, Keychain Deny and an ignored prompt degrade to `unknown` (45.009 s), the warm sidecar drains in 2.4 s. Two gate-found renderer defects fixed same day (dismiss hydration at mount; Epic user info rebuilt on every mount). Amazon zero-installed no-op accepted as a spec boundary; A3/A6 deferred (nile encrypts its tokens). | ✓ Good — UAT 10/11 pass + 1 deferred, verification 9/9, 46 threats closed, Nyquist compliant; four review warnings and the Amazon arm remain as triaged todos |

| **Bridged games talk to native Mac Steam, never a bottled Windows Steam client** (v0.9, Phases 51–60) | One Steam client the user already runs. Bottled Steam is a narrow fallback, and only DRM might justify it. Phase 56 kept even SteamStub titles on the bridge by fetching Valve's genuine `steamclient64.dll` and trampolining it. | ✓ Good. Phases 51–60 all verified; known-bad titles stay known-bad and are not rerouted to bottled Steam |
| **No authenticated CM logon outside explicit user actions** (v0.9, Phase 54) | Any authenticated steam-user logon landing while Mac Steam is online signs its Friends list out. Public data goes through an anonymous session, and Refresh, sign-in and installs go through one gated entry point. | ✓ Good. Live gate 13/13; `steamAuthSessionPolicy.test.ts` rules A–K enforce it |
| **CrossOver first, one pinned Wine-Staging + DXVK build as fallback** (v0.9, Phase 59) | CrossOver trial expiry and breakage were stranding bridged titles. One pinned build per release keeps the support surface small; overrides are advanced and unsupported unless CrossOver. | ✓ Good. S9 resolved in v0.10 Phase 76: the DRM branch reconciles the bottle marker and switches to CrossOver (or refuses) before launch |
| **Port Steam slices to Rust with the Phase 63 recipe** (v0.10, Phases 63, 73, 75, 79, 80) | Tauri-free crate + CLI, rustInvoke with TS signatures unchanged, parity harness, dev fallback flag, live gate, then delete the TypeScript behind a deletion gate | ✓ Good. Five slices shipped this way; the recipe carries into v0.11 sidecar retirement |
| **Backend module state to zero, enforced by tests** (v0.10, Phases 66–66.4) | Boot-built services, one process runner, ratchets that only shrink, then a zero-tolerance census | ✓ Good. Census is a test; WR-02 blind spots (four mutation shapes) are open |
| **Restart-on-Play replaces the restart hold** (v0.10, Phase 81) | The hold released only when the recorded Steam pid exited, so a sign-in rescan left games stuck | — Pending: the 1026 waiting-edge button is unverified live |
| **IsThereAnyDeal replaces CheapShark** (v0.10, Phase 47) | Prices in the user's currency; embedded key with hard caching, no proxy | ✓ Good. Deals browser stays gated on ITAD's written confirmation |
| **Port known-fixes to Rust behind TS-recorded goldens** (v0.11, Phase 88; SVC-03 split into 88–88.3, D-30) | Record golden traces from the TypeScript first, replay them in Rust, shim the sidecar onto rustInvoke channels with settle helpers so a rejected call never fails a launch, then delete the TS behind a gate that went red first; sub-phases close on goldens plus three-OS CI, live gate deferred to 88.3 | ✓ Good. 353 golden cases replay on three OSes; 32 review findings open (gzip bytes not independently compared, Windows release checkout needs `core.longpaths`). 88.1: the goldens missed a Windows-only regression (CR-01, setupEnvVars rejected settings with no wine) because no case ran on that platform axis; the real escapes are missing platform axes, not cross-suite pairs, so every builder now has a per-platform case. 88.3 (live gate): the two code-review fix rounds were the real test of the funnel's concurrency; round 1's fixes reopened three findings (a re-adoption race, unbound parked joins, a double log rotation) that only a round-2 review caught, and the operator's live re-runs on the round-2 build closed the phase |

### Deferred / Follow-up

- **steam-user license corroboration** — read license `payment_method === EPaymentMethod.ActivationCode` + `time_created` to auto-mark-redeemed (still undoable) keys revealed on Humble's website before GameLib synced. Interim signal is `ownedElsewhere` + the D-72 owned-note. Scope: future phase (post-Phase-14).

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd:complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-12-10 after Phase 90.4 (Steam redundant-work and consistency tidy-up): 14/14 plans incl. gap closure 90.4-09..14 (WR-01, WR-02, G-90.4-2), verified passed 21/21; no requirement changes (tidy-up phase, no mapped IDs)*
