# Phase 92: GOG runner (first of two sub-phases; 92.1 shares the CONTEXT) - Research

**Researched:** 2026-12-03
**Domain:** Porting a TypeScript store manager (GOG: gogdl + comet, cloud saves, presence, Windows elevation) into a Tauri-free Rust crate behind the 88.x launch funnel, with golden parity, scheduled TS survivors and delete gates
**Confidence:** MEDIUM-HIGH (codebase facts HIGH, read this session; gogdl/comet behaviour MEDIUM, from `--help` on the bundled binaries plus upstream source on `main`; several scope questions need a user ruling, see Headline findings)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

### Split and gate placement
- **D-01:** **Split now: 92 = GOG, 92.1 = Amazon + sideload + `storeManagerCommon` + the
  `ManagerHooks` deletion.** About 8.1k lines in total, twice 91. 92 carries `save_sync`, comet,
  GOG presence and the Windows elevation path; 92.1 carries nile, sideload, `storeManagerCommon` and
  the channel deletion, which can only land once gog, nile and sideload are all off it. Phase 93 now
  depends on 92.1. Both sub-phases share this CONTEXT; each gets its own RESEARCH and plans. The
  planner may still propose a further split at plan time if a sub-phase goes over the planning
  context budget (91 D-09 shape).
- **D-02:** **One operator gate at the end of 92.1, covering GOG, Amazon and sideload.** It is
  written as `92.1-HUMAN-UAT.md` **before 92's coding** (v0.11 rule: gates before coding), in the
  UAT item shape (`Skill("gamelib-conventions")`), on a signed 92.1 build installed over the
  previous signed build. 92 closes on goldens, three-OS CI and its delete gates, with no signed
  build of its own (the 88.1 shape). Offline steps follow the offline-UAT memory (network off only
  for the action). Items:
  1. **Upgrade survival.** The upgrade keeps the GOG and Amazon sign-ins (no Keychain prompt), both
     libraries, installed games, sideloaded apps and per-game settings. A `kill -9` of GameLib
     mid-GOG-install followed by reopening shows the game incomplete and resumable.
  2. **GOG install → launch → uninstall.** Install a small GOG title through the download queue,
     launch it (playtime recorded, game output in the per-game log through the 88 D-29 capture),
     then uninstall it. Two launches: one native macOS GOG title and one Windows GOG title on
     CrossOver, both chosen by the operator (D-07).
  3. **GOG update, repair, move, import.** An update clears its badge and the badge stays cleared
     after a restart, repair finishes, a moved game still launches from its new folder, and import
     adopts an existing install folder. The Racine and Bloody Hell install state is correct (folded
     todo, D-09).
  4. **GOG cloud-save round trip** (D-04).
  5. **GOG sign-out/in.** Sign out, then open the GOG login: it asks for credentials again. Sign in
     again and the library loads.
  6. **Amazon.** Sign in, the library loads, then install, launch (on CrossOver; Amazon titles are
     Windows-only) and uninstall an Amazon title the operator picks (D-06).
  7. **Sideload.** Add a sideloaded app, launch it, remove it.
  8. **Discord.** General Settings no longer shows a Discord presence toggle (D-08).

### Cloud saves (SC1)
- **D-03:** **The save-sync transcripts are captured live in both directions on a throwaway title.**
  Claude runs gogdl save-sync download and upload against a scratch local save folder for a GOG
  title whose cloud saves the operator does not care about (the operator picks it). Upload does
  write to the operator's real GOG cloud, for that title only, and is allowed. Conflict and
  timestamp-skew cases are built from the TS tests and gogdl's behaviour and are marked `synthetic`
  (91 D-04 shape).
- **D-04:** **The gate proves one round trip on one title.** Play a GOG title with cloud saves,
  quit (upload runs), delete the local save, launch again: the save comes back from the cloud. Also
  check the save path GameLib shows is correct. The Wine-prefix save-path resolution
  (`getDefaultGogSavePaths` under a bottle, the redirected Documents lookup) is proven by goldens
  only, not live.

### Transcript capture (carried from 91 D-01..D-05, applied to gogdl, comet and nile)
- **D-05:** **Claude captures the read-only and state-changing transcripts against scratch copies
  of the operator's signed-in GOG and Amazon credentials and a scratch install folder.** The
  operator's real `gog_store` / nile config, `installed.json` and library files are never written;
  token refreshes land in the copies. Fixtures are redacted before commit (account IDs, user
  names, tokens, emails, home paths), a test fails if a known identifier from the capture machine
  shows up in a committed fixture, and each fixture records the binary version it came from.
  Network-down is captured live with the network off only for the command. An expired login uses a
  copy with a corrupted token. Anything else is synthetic and labelled. Windows and Linux reuse the
  Mac captures with the paths rewritten. Research confirms which lines differ by OS, for example
  the Windows elevation and redist lines.
- **D-06:** **Amazon is captured and gated on a real title.** The operator has an Amazon account
  with installable games and picks the capture and gate title. It runs on CrossOver.

### Launch coverage
- **D-07:** **GOG launches in the gate: one native macOS GOG title and one Windows GOG title on
  CrossOver.** Comet (`experimentalFeatures.cometSupport`, the GalaxyCommunication dummy step) is
  proven by goldens, not a gate launch.

### Discord (SC2)
- **D-08:** **Remove the dead toggle; keep the key.** The Discord client is already gone
  (`launchAdapters.ts`: "without the Discord client, which is gone"), but
  `src/frontend/screens/Settings/components/DiscordRPC.tsx` still renders a working-looking
  "Enable Discord presence" toggle in General Settings. 92 deletes the component, its export, its
  `GeneralSettings` use, its i18n strings and the `discordRPC` entry in the settings schema / IPC
  snapshot. An existing `discordRPC` value in a user's `config.json` is **kept as an unknown key**
  (FND-06), with no migration. A gate test fails if a Discord client dependency or the toggle comes
  back. The phase records the operator decision of 2026-11-17 (REQUIREMENTS Out of Scope) as the
  reason. GOG's own online presence (`presence.ts`, `disableGOGPresence`) is a different feature
  and is ported as it is.

### Folded Todos
Each folded todo is one deliberate change recorded in the relevant golden's `deltas.json`, never
mixed into a parity diff (D-13). The golden is recorded from the TS first, then the change lands as
its own commit. Each todo is closed when its change lands.
- **D-09:** `2026-11-24-library-install-state-disagrees-with-disk-racine-bloody-hell` (medium,
  live-gate; 92). `gog_library.json` says Racine is not installed while `gog_store/installed.json`
  and the disk say installed, and Bloody Hell's path is broken. Research finds the cause. The Rust
  GOG library reconciles install state against `installed.json` and the disk. Live proof is gate
  item 3.
- **D-10:** `2026-11-27-auth-log-sanitizers-leave-nested-tokens-and-add-absent-keys` (minor; gog in
  92, nile in 92.1). The Rust sanitizers redact token keys at any depth and add no keys a line
  never carried. Update the 88.2 `redaction` golden with a `deltas.json` entry. This is
  security-relevant: a nested token currently reaches the log.
- **D-11:** The GOG refresh races (minor; 92):
  `2026-11-25-gog-double-refresh-on-reconnect` (two back-to-back library refreshes when the
  connection returns) and `2026-11-25-version-change-clear-races-startup-gog-refresh` (the
  version-change cache clear empties `gog_api_info.json` under the startup refresh). The Rust GOG
  library refresh is single-flight, and the version-change clear is ordered before or serialized
  with the startup refresh. See `.planning/debug/resolved/gog-offline-empties-cache.md`.
- **D-12a:** The small runner and sideload quirks (minor):
  `2026-11-27-call-runner-finds-the-nile-app-name-before-dropping-empty-arguments` (92.1: derive
  the nile app name after empty arguments are dropped; 88.2 `runner` golden delta),
  `2026-11-25-gog-dummy-install-copies-to-an-empty-path-when-winepath-answers-nothing` (92: the
  GalaxyCommunication dummy step stops with a logged error when `winepath` answers empty; 88.1
  `prepare_wine` golden delta), and
  `2026-11-25-known-fix-readers-read-undefined-store-file-for-sideload` (92.1: the known-fix readers
  do not look up `<id>-undefined.json` for sideload; the 88 known-fix golden delta).

### Download manager seam
- **D-12:** **The TS download manager reaches the Rust GOG (92) and nile (92.1) install and update
  through typed shims until 93** (90 D-06, 91 D-12 shape). Each shim is a schedule-test row whose
  deleting phase is 93. Every other GOG, nile and sideload channel becomes a native Rust handler
  with no sidecar fallback; the zod entry is deleted and the IPC snapshot regenerated (83
  D-04/D-06/D-07).

### Carried forward (already decided, not re-asked)
- **D-13:** Goldens are recorded from the TS before porting (88 D-11 shape, Phase 82 D-05
  vacuous-pass guards). Runner-command goldens record argv, env, the redacted log line and the
  streamed line sequence (88 D-14). The TS is deleted once its goldens pass, with no flag; a
  failure is fixed in Rust, never by bringing the TS back (87 D-06, 88 D-18). Quirks not folded
  above are copied for parity and each one is filed as a todo with the three triage keys (86 D-03,
  88 D-20).
- **D-14:** Event names and payloads stay the same, so the renderer is untouched apart from D-08
  (86 D-08, 88 D-23).
- **D-15:** macOS is the live platform. Windows and Linux are proven by golden replay on the
  three-OS CI matrix. Real Windows/Linux gogdl and nile output, and the live UAC check
  (`2026-11-20-gog-windows-elevation-live-check`), move to Phase 99 (88 D-16, 91 D-19).
- **D-16:** The launch funnel is already Rust (88.3). gog's (92), nile's and sideload's (92.1)
  `launch()`, `syncSaves`, `forceUninstall`, `getSettings` and the settings write-back become Rust
  implementations of the trait, and 92.1 deletes the `ManagerHooks` channel (88 D-26, 91 D-16).
- **D-17:** Every spawn goes through `gamelib-proc`. Games are `SpawnClass::Game`. gogdl, comet and
  nile runner commands are `SpawnClass::Helper` through the 88.2 runner, which already owns abort,
  redaction and the Windows Game Job kill (`kill_game_tree`, 88.2-06), the answer to the research
  flag's "Windows kill". Comet runs beside the game: research decides whether it is a Helper tied
  to the game session or a Game, and it must not outlive the game. In-flight work holds a Shutdown
  Registrant, exit work fits `ExitBudget::DEFAULT`, and boot work (the startup GOG refresh, D-11)
  is bounded. Load `Skill("gamelib-conventions")` before planning.
- **D-18:** Two-profile rule: the TS golden harness is isolated with `createFakeHomeProfile()`. The
  D-03/D-05 captures are a named real-profile arm (scratch copies of the operator's GOG and Amazon
  credentials), justified by SC1 and the parsers.
- **D-19:** v0.11 rules: the gate is written before coding (D-02), and each sub-phase's last plan
  leaves no TS or registration for the modules it ported, except the D-12 shims (and, at the end of
  92, the `ManagerHooks` channel that 92.1 deletes).

### Claude's Discretion
- The crate layout: `gamelib-gog` and `gamelib-nile` (+cli) crates, or one runner crate per store
  as the `82-STATE-OWNERSHIP.md` rows name them, following the `gamelib-legendary` shape from 91;
  where sideload lives (small: possibly in `gamelib-launch` or its own crate). Dependencies point
  at `gamelib-launch`, `gamelib-proc` and `gamelib-store`, never the reverse.
- Where `save_sync`'s Rust lands (the GOG crate, or a shared save-path module that 91's legendary
  `syncSaves` also uses), as long as the legendary goldens stay green.
- The parser design, the fixture format and the redaction tooling (reuse 91's if it fits).
- How GOG sign-out reaches the login-window cookie and storage ops; the TS `loginWindowSeam` keeps
  only its Humble user after 92.1.
- The plan and wave breakdown inside each sub-phase (research suggests parsers first).

### Deferred Ideas (OUT OF SCOPE)

- Real Windows/Linux gogdl and nile output, and the live GOG Windows UAC check → Phase 99 (D-15).
- Install and update shims → deleted in 93 (D-12).
- A comet launch in the live gate → not planned; goldens only (D-07).

### Reviewed Todos (not folded)
`todo.match-phase 92` matched 72 pending todos, nearly all on generic keywords. Reviewed and left:
`2026-11-20-gog-windows-elevation-live-check` (Windows live check, Phase 99),
`2026-11-25-offline-library-shows-no-cover-art` (renderer art caching, not a runner port),
`2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers` and the other 88.x runner
and launch quirks (owned by their recording phases), the 94 Humble and shortcut todos, and the
CrossOver trial, packaged blank render and unsigned Windows releases todos (not 92).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| STO-02 | GOG (gogdl/comet): sign-in, library, install/update/repair/move/uninstall, launch and cloud saves work as before [VERIFIED: .planning/REQUIREMENTS-v0.11.md:42] | The TS inventory and surviving-consumer problem (Headlines 2-6), the gogdl/comet command surface (Standard Stack, Code Examples), the crate and seam design (Architecture Patterns), the golden families (Validation Architecture), the Discord gate (Headline 7), the folded todos (Headlines 8-9) |
</phase_requirements>

## Project Constraints (from CLAUDE.md)

- GameLib is independent; do not raise deviation from upstream Heroic as a concern. [CITED: CLAUDE.md "Constraints"]
- Spawn child processes from Rust through `gamelib-proc` (`SpawnClass::Helper`; `Game` only for what must outlive GameLib); hold a `gamelib_core::shutdown::global()` Registrant for in-flight work; exit work fits `ExitBudget::DEFAULT` (5 s); bound boot work; never `PR_SET_PDEATHSIG`, never a hand-rolled kill. [CITED: CLAUDE.md Conventions table; Skill gamelib-conventions "The Rust shutdown contract"]
- Spawns from `src/` or `meta/` use `createFakeHomeProfile()`, never a hand-rolled env literal; isolated by default plus a named, justified real-profile arm (the D-05 captures are that arm). [CITED: CLAUDE.md; gamelib-conventions "Fake-HOME isolation"]
- Sidecar handles created in TS shims: `unref()` every timer/watcher/socket, and leave no unbounded in-flight work at boot. [CITED: gamelib-conventions "The sidecar's exit contract"]
- New `.planning/todos/pending/` files carry `severity:`, `platform:`, `ready:` in that order, bare lowercase values (every quirk filed under D-13 needs them). [CITED: gamelib-conventions "Todo triage frontmatter"]
- `*-UAT.md` items: `### N.` heading at column 0, inline `expected:`, `result:` opening with a bare status word (applies to `92.1-HUMAN-UAT.md`). [CITED: gamelib-conventions "UAT item shape"]
- Every task `<verify>` runs `npx prettier --check` over the exact non-ignored paths it wrote; `.planning/`, `public/locales/` and `.claude` are prettier-ignored, so omit the check for those and say so. [CITED: gamelib-conventions "A formatter check belongs in every task's <verify>"]
- Codebase questions go through `graphify query` first; never read `graphify-out/GRAPH_REPORT.md` or `graph.json`; run `graphify update .` after code changes. Planning questions go through `gsd-graph`. [CITED: CLAUDE.md "graphify", "gsd-graph"]
- Start edits through a GSD command; `gsd-tools commit` without `--files` sweeps every dirty `.planning` file (memory: "GSD commit sweeps .planning"). [CITED: CLAUDE.md "GSD Workflow Enforcement"; MEMORY.md]
- Dev launch is `pnpm tauri:dev`; a backend change needs `pnpm build:sidecar` before a live test (memories). [CITED: MEMORY.md]

## Headline findings (the planner must read these first)

Starred items touch a locked decision or the ROADMAP wording and need a planner or user ruling (see Open Questions).

1. **\* Phase 91 is not planned, and 92 depends on it.** The ROADMAP shows "Phase 91: Epic (legendary) runner — not planned" and `91-epic-legendary-runner/` holds only CONTEXT and DISCUSSION-LOG; there is no `gamelib-legendary` crate in `src-tauri/crates/`. [VERIFIED: ls of the phase dir and crates dir; ROADMAP.md:200] CONTEXT's "copy `gamelib-legendary`" and many schedule rows ("legendary's launch leaves in 91") assume 91 lands first. Things 91 would normally establish that 92 also needs: the per-runner Rust `ManagerHooks` routing in the shell (a composite over `SidecarManagerHooks`), a Rust `getWineFlags` port, a Rust save-path module for `save_sync.ts`'s legendary arm, the oracle harness and fixture-redaction tooling for runner transcripts, and the delete-gate shape for a store manager. **Recommendation:** plan 92 so that its Wave 0 *checks* for each of these at HEAD and builds the missing ones in `gamelib-launch` (shared), not in `gamelib-gog`, so 91 (or 92.1) reuses them. If 91 executes first, those tasks shrink to "reuse". `save_sync.ts` is on 92's delete list but its `getDefaultLegendarySavePath` arm is Epic code: whichever phase runs second deletes the file; the `getDefaultSavePath` channel (legendary, gog; nile/sideload/steam answer `''`) can go native once both arms are Rust.

2. **\* SC3 ("the gog TypeScript ... deleted in this phase") can only hold by name, as in Phase 90.** Production TS outside `storeManagers/gog/` that 92 does not delete still calls the GOG manager or the gog stores: [VERIFIED: grep of `storeManagers/gog`, `library['gog']`, `library.gog`, `stores.gog` outside the directory, this session]

   | Surviving caller | Its phase | What it uses |
   |---|---|---|
   | `sidecar/installFlowRegistration.ts`, `runnerMiscFlowRegistration.ts`, `settingsFlowRegistration.ts`, `appShellFlowRegistration.ts`, `engineWineResolvers.ts`, `gamedetails/dispatch.ts`, `protocol.ts` | cross-runner TS (92.1 for the nile/sideload half; `gamedetails/` and `protocol.ts` are 98 per the 88 amendment) | `managers.library[runner].getGame(app).{install,uninstall,moveInstall,repair,importGame,getSettings,getGameInfo,getExtraInfo,getAchievements,isNative,syncSaves,getBranchPassword,setBranchPassword,getGOGPlaytime}`, `library.gog.{getLinuxInstallersLanguages,checkForOfflineInstallerChanges,getCyberpunkMods,setCyberpunkModConfig,refreshInstalled}` |
   | `sidecar/steamFlowRegistration.ts` `handleRefreshLibrary` | 98 (the generic fan-out, 90 Headline 2) | `managers.library[runner].refresh()` |
   | `downloadmanager/downloadqueue.ts`, `downloadmanager/utils.ts` | 93 | `getGame().install/update/stop/getGameInfo()` (synchronous), `getInstallInfo`, `createRedistDMQueueElement` (`gog/redist.ts`), `deriveGogPaths` (`gog/constants.ts`) |
   | `signInProbe/pass.ts`, `runnerProbes.ts`, `verdict.ts` | the generic probe pass (Headline 6) | `GOGUser.isLoggedIn` (sync), `getCredentialsWithVerdict`, `stores.gog.configStore` `expired` |
   | `safety/knownInstalls.ts` | cross-store (every destructive op) | `library.gog.getListOfGames()` (sync) |
   | `humbleshortcuts/shortcuts.ts` resolver inputs (94) | 94 resolver rows `deletedBy: 92` | `libraryManagers.gog.getProductApi`, `getExecutable` |
   | `info/discounts.ts`, `utils/helperBinaries/index.ts`, `utils.ts` (`clearCache` achievements), `services/types.ts`, `storeManagers/index.ts` (`buildLaunchHooks` gog arm), `stores/createStores.ts`, `sidecar/bootstrap.ts` (gog-runtime, gog-presence, playtime drain, user reconcile) | mixed | `GOGUser.getCredentials`, gogdl `--version`, the gog store family, the presence hooks |

   **Recommendation (the 90 P-01 shape, user-approved there as 90 D-23/D-24):** delete `storeManagers/gog/*.ts`, `save_sync.ts` (subject to Headline 1) and the GOG-only sidecar registrations by name; replace the `managers.library.gog` entry with one new, scheduled TS facade (for example `src/backend/storeManagers/gogRust/`) that implements `LibraryManager` / `Game` as typed `requestRustInvoke` calls, one schedule row per member with the `deletedBy` of its last caller (92.1, 93, 98). Synchronous members (`getGameInfo`, `getListOfGames`, `isNative`, `getLaunchOptions`) read a read-only TS mirror of `gog_library` + `gogInstalledGamesStore` that Rust is the sole writer of (Headline 5). Ask the user to confirm SC3 reads "by name" for 92.

3. **\* Cross-runner channels cannot go native in 92; only the GOG-only ones can.** The native router is channel-exclusive with no fallback (83 D-04: "a hit is answered here on any outcome and the sidecar is never asked"). [VERIFIED: src-tauri/src/native_router.rs:1-8] `install`, `uninstall`, `importGame`, `moveInstall`, `updateGame`, `repair`, `getInstallInfo`, `getGameInfo`, `getGameSettings`, `getExtraInfo`, `getAchievements`, `isNative`, `isGameAvailable`, `getLaunchOptions`, `changeInstallPath`, `changeGameVersionPinnedStatus`, `getDefaultSavePath`, `syncSaves`, `getPlaytimeFromRunner`, `refreshLibrary` all carry a `runner` and still serve nile and sideload (TS until 92.1). [VERIFIED: src/common/types/ipc/{install,gameDetails,runnerMisc,settings}.ts channel names, this session] None of them is in `nativeChannels.json` today. [VERIFIED: nativeChannels.json, 60 channels listed this session] The channels that are GOG-only and can go native in 92: `authGOG`, `logoutGOG` (send), `syncGOGSaves`, `getGOGLinuxInstallersLangs`, `getGogdlVersion`, `getPrivateBranchPassword`, `setPrivateBranchPassword`, `getGogDiscounts`. **Recommendation:** D-12's "every other GOG channel becomes a native Rust handler" is read as "every GOG-only channel"; the cross-runner ones stay on the sidecar, reach Rust through the facade (Headline 2), and go native in 92.1 when nile and sideload leave (or 98 for `refreshLibrary`). Needs the same user ruling as 90's Headline 2.

4. **\* 51 schedule rows say `deletedBy: 92`, and almost none can be deleted in 92.** Counts: `engineWineShimSchedule.test.ts` 21, `humbleShortcutsShimSchedule.test.ts` 17, `infoShimSchedule.test.ts` 4, `launchPortComplete.test.ts` 9. [VERIFIED: grep counts this session] Their caller lists include nile, sideload, `storeManagerCommon`, Steam and bridge files, for example `LAUNCH_SHIM_IMPORTERS` includes `src/backend/storeManagers/nile/setup.ts`, `RUNNER_SHIM_IMPORTERS` includes `nile/games.ts` and `sideload/games.ts`, `ENGINE_TWIN_IMPORTERS` and `KNOWN_FIX_TWIN_IMPORTERS` include `storeManagers/steam/bridge/*`, `SHORTCUT_RESOLVER_CALLERS` includes `steam/games.ts` and `sideload/library.ts`, `WIKI_CALLERS` is `storeManagerCommon/umuGameId.ts` and `utils.ts`, and `removeRecentGame` is called by `sideload/games.ts` and `steam/launchDispatch.ts`. [VERIFIED: the constants extracted from the three schedule tests this session] Only rows with no live caller (`getUserAgent`, `createSeam`: `callers: []`) and rows whose last caller is GOG-only (`getGogDiscounts`, if its channel goes native) are deletable in 92. Three tests also cannot express 92.1 yet:
   - `humbleShortcutsShimSchedule.test.ts:78-80`: `ALLOWED_DELETED_BY: readonly number[] = [ 88, 89, 90, 90.1, 90.2, 91, 92, 93, 94, 95, 96, 97, 98, 99 ]` (no `92.1`) [VERIFIED: read this session]
   - `infoShimSchedule.test.ts:303-308`: `'every row is scheduled for deletion in an integer phase 87..99'` with `expect(Number.isInteger(row.deletedBy)).toBe(true)` [VERIFIED: read this session]
   - `launchPortComplete.test.ts:189`: `const KNOWN_FIX_DELETED_BY: readonly number[] = [88.1, 92, 93, 97]`, plus `INTERIM_GLUE_DELETED_BY` `[92, 96, 97]` (line 501) and `LAUNCH_GLUE_DELETED_BY` `[90.2, 92, 96, 97, 98]` (line 1275) [VERIFIED: 189 read this session; 501 and 1275 from grep]

   `engineWineShimSchedule.test.ts` and `steamLibShimSchedule.test.ts` already read decimal phases from the `### Phase N.M:` ROADMAP headings. [VERIFIED: engineWineShimSchedule.test.ts:1608-1628 grep] **Recommendation:** a Wave 0 task produces the per-row table at HEAD (row, file, callers, last caller's phase, new `deletedBy`), teaches the three tests to accept 92.1 (prefer reading the ROADMAP headings, the engineWine way), and amends all four tests in one commit, exactly as 90-03 did.

5. **\* The GOG store mirrors cannot all be deleted in 92, and the nile/sideload cells must move to 92.1.** `storeMirrorSchedule.test.ts:107-147` schedules `gogConfigStore`, `gogInstalledGamesStore`, `gogSyncStore`, `gogPrivateBranches`, `gog_library`, `gog_api_info`, `gog_achievements`, `gog_install_info`, `gog_playtime_sync_queue`, plus `nileConfigStore`, `sideloadedStore`, `nile_library`, `nile_install_info`, `humbleConfigStore` and `macArchStore`, all at `92`. [VERIFIED: read this session] With the split, the four nile/sideload cells move to 92.1 (decimal cells are allowed: `Number('90.2')` parses, per the 2026-12-02 amendment of `82-STATE-OWNERSHIP.md`). The GOG cells split by reader:
   - **Synchronous TS readers survive 92**: `gog_library` + `gogInstalledGamesStore` (download manager `getGameInfo`, `knownInstalls.getListOfGames`, the facade's sync members), `gogConfigStore` (`verdict.ts` `expired`, `isLoggedIn` in `pass.ts`). Keep these as read-only mirrors, Rust the sole writer (the 94 D-24 `humbleConfigStore` shape), deleted with their last reader.
   - **No TS reader after the facade**: `gog_api_info`, `gog_achievements` (except `utils.ts` `clearCache`, which can become a Rust op), `gog_install_info`, `gog_playtime_sync_queue`, `gogSyncStore`, `gogPrivateBranches`: deletable in 92 once the census confirms it.
   - `macArchStore: 92` needs GOG's `checkInstalledMacArch` / `scheduleMacArchSweep` / `offerWindowsReinstall` path (`macArch/recovery.ts`) in Rust **and** legendary's (91) gone. [VERIFIED: 82-STATE-OWNERSHIP.md:45, 260]
   - `humbleConfigStore: 92` rests on "the sign-in probe pass ports last, in 92" (Headline 6).
   Amend `82-STATE-OWNERSHIP.md` and `storeMirrorSchedule.test.ts` together (the established rule). [VERIFIED: 82-STATE-OWNERSHIP.md amendments 2026-11-22..2026-12-02]

6. **\* The generic sign-in probe pass is unowned: 82 says "ports last, in 92", 92-CONTEXT does not mention it.** The 94 amendment moved `humbleConfigStore`'s mirror to 92 because "`signInProbe/verdict.ts` and `pass.ts` ... the sign-in probe pass ports last, in 92"; 94-RESEARCH says "Generic cross-store pass is owned by 91/92". [VERIFIED: 82-STATE-OWNERSHIP.md:245; 94-RESEARCH.md:87] The in-memory row `sign-in-probe-state` puts its `R*` in the 94 column, but 94's plans keep the TS probe and add a Humble resolver and view (94-27..29). [VERIFIED: 82-STATE-OWNERSHIP.md in-memory table; 94 plan objectives] The pass covers legendary, gog and nile (`SIGN_IN_PROBE_ABORT_IDS.gog = 'gogdl-get-credentials'`), so with the split it can only be deleted in 92.1. **Recommendation:** in 92, Rust owns GOG sign-in state (`isLoggedIn`, `expired`, `userData`, the credential TTL cache and single-flight), sends an ack-less one-way frame `gogSignInChanged { kind: 'signedIn' | 'signedOut' | 'verdict', outcome? }` (the 90 `steamSignInChanged` shape, `steam/session/signInFrames.ts`), and the TS probe pass's GOG arm calls one resolver op (`gog_probe_session` returning `{ credentialsPresent, verdict }`) plus reads `isLoggedIn` from the read-only `gogConfigStore` mirror; the pass, `verdict.ts`, `outcomes.ts` and `sessionEpoch.ts` port in 92.1 with the last runner. Move `humbleConfigStore`'s cell 92 → 92.1 and the `sign-in-probe-state` `*` to 92.1. Needs a user ruling because it extends 92.1's scope.

7. **\* SC2's toggle half is already done; the "delete the schema key" half was deliberately not done, for a measured reason.** Quick `261128-tpe` (commits `d855667eb`, `4bce14f54`, `76ed12fb7`, `da7a005bf`) deleted `DiscordRPC.tsx`, its barrel export, its `GeneralSettings` use, the two `gamelib.json` strings and the presence-baseline pairs, and closed `2026-11-25-discord-rpc-setting-inert-after-88-1`. [VERIFIED: git log and 261128-tpe-SUMMARY.md this session] It **kept** `discordRPC` declared in `AppSettings` (`src/common/types.ts:157-158`, commented "Retired with Discord presence") and `appSettingsSchema` (`settingsSchema.ts:166`), because `appSettingsSchema` is `z.strictObject`, the generated `gamelib-store/src/schemas.json` `settingsGlobal` node is `mode: strict`, the Rust v1→v2 migration strip deletes undeclared keys from older configs, and the recorded TS-oracle corpus outputs (`tests/fixtures/corpus-expected/backups/`, not re-recordable) carry the key. [VERIFIED: 261128-tpe-PLAN.md objective; grep of `discordRPC` this session] Deleting the schema entry as D-08 literally says would therefore *drop* the key from older configs on migration, the opposite of D-08's "kept as an unknown key". No Discord gate test exists yet (no test greps for a Discord dependency or the toggle). [VERIFIED: grep of test files for `discord` this session; `package.json` and every `Cargo.toml` have no Discord dependency] **What 92 still owes for SC2:** (a) the gate test, (b) the recorded decision. **Recommendation:** keep the key declared (it already reads as retired), and write the gate (e.g. `src/backend/__tests__/discordPresenceAbsent.test.ts`) to fail on: any `discord` dependency in `package.json` or any `Cargo.toml`; `DiscordRPC`/`discordPresence` in `src/frontend`; a `discordPresence` key in `public/locales/en/gamelib.json`; any `discord-rpc`/`@xhayper` import under `src/` or `src-tauri/`; and allow exactly the retired declarations (`types.ts`, `settingsSchema.ts`, the generated `ipcSchemaSnapshot.json` and `schemas.json`, the settings parity fixture, the upstream `translation.json` strings that `i18n-churn-guard` protects). Include a planted-violation self-test (the anti-vacuity pattern). Ask the user to confirm "keep the declared key" supersedes D-08's schema-deletion clause.

8. **Two of D-11's todos and D-12a's GOG todo are already closed; in 92 they are parity, not deltas.** `2026-11-25-gog-double-refresh-on-reconnect` (quick 261128-u6z and 261129-cn6, renderer-only), `2026-11-25-version-change-clear-races-startup-gog-refresh` (quick 261129-cn7: `CacheStore.clearGeneration`, at most 3 refresh passes, single in-flight `refresh()`, a pass a clear lands in discards its batch) and `2026-11-25-gog-dummy-install-copies-to-an-empty-path-when-winepath-answers-nothing` (quick 261128-a20, already in Rust with a `prepare_wine` delta) are all in `todos/completed/`. [VERIFIED: read this session] The TS at HEAD already has `refreshInFlight` and `MAX_REFRESH_PASSES = 3` (`library.ts:91,555-595`). So the GOG refresh goldens record the fixed behaviour and the Rust port matches them with no `deltas.json` entry; the Rust version needs its own clear-generation signal (StoreHost has no `use_in_memory`/`discard`, see Pitfall 4). Only D-09 and D-10 remain as deliberate 92 changes.

9. **D-09: the persisted data is consistent; "Racine shows not installed" is not explained by `is_installed: False`.** Read-only inspection of the operator's profile: every entry in `store_cache/gog_library.json` has `is_installed: False` and an `install` of only `is_dlc`, **including Balrum, which is installed and shown installed**; `gog_store/installed.json` lists Racine (`'1192621307'`, string, `windows`) at `~/Games/GameLib/Racine`, which exists. [VERIFIED: python read of both files this session] That is by design: `refreshPass` writes `gamesObjects` built from `unifiedObject` ("Create new object to not write install data into library store") and the renderer's `loadGOGLibrary` overlays `gogInstalledGamesStore` by `installedGame.appName === game.app_name`. [VERIFIED: library.ts:700-712; src/frontend/state/libraryState.ts:169-184] So the 87-59 observation misread the cache, and the live "not installed" display has another cause in the overlay or push path (a stale renderer snapshot, a missed `storeChanged` for `installed`, or a `pushGameToLibrary` from an install path that ran before the installed write). It is not reproducible from disk now. **Bloody Hell:** `installed.json` records `~/Games/GameLib/Bloody Hell`; the folder on disk is `Bloody Hell x` (mtime 2026-11-07); no code in `src/` or `src-tauri/` appends ` x`. It is an external rename, not a code defect. [VERIFIED: ls and stat this session; grep for an ` x` suffix] **Recommendation:** the Rust GOG library (a) owns the overlay itself and returns overlaid entries from every read and push (no renderer-side join needed for correctness), (b) on load checks each installed entry's `install_path` and marks a missing folder (the launch path already asks `askForceUninstall` on a missing folder), and (c) records this as one `deltas.json` entry. Both Windows entries also carry `folder_name: ''`, which `install()` treats as an error ("game info folder is undefined in GOG install"); include a golden for it.

10. **The 82 table contradicts D-08 on GOG presence.** The `gog-runtime` in-memory row says "the presence keep-alive slot is dropped (Discord decision)", but D-08 says GOG's own presence (`presence.ts`, `disableGOGPresence`) "is a different feature and is ported as it is". [VERIFIED: 82-STATE-OWNERSHIP.md gog-runtime row] D-08 is later and explicit; amend the row's note in the 92 amendment.

11. **Windows quoting: do not reuse the runner's `windows_argument` for elevation.** The Rust runner's `windows_argument` **always** wraps in double quotes ("both of those wrap only an argument that needs it, this always wraps"), while the TS `toWindowsArgument` wraps only when the argument is empty or holds whitespace or `"`; `powershell_literal` exists but is private (`fn`), and the GOG path literal also backtick-escapes `` ` ``, `[` and `]` (`toPowerShellPathLiteral`). [VERIFIED: call_runner.rs:270-337 and windowsElevation.ts:33-63, read via sed this session] **Recommendation:** make `powershell_literal` `pub` in `gamelib-launch` (one implementation of the five-quote doubling) and port `toWindowsArgument`'s conditional wrap, `toPowerShellPathLiteral`, `startProcessStatement`, `batchStatement` (`MAX_BATCH_STATEMENT_CHARS = 30_000`), the `-EncodedCommand` form and the retry loop into `gamelib-gog::elevation` with the existing `windowsElevation.test.ts` and `setupElevation.win32.test.ts` vectors as Rust tests.

12. **`getWineFlags` is still TypeScript and is shared by legendary, gog and nile.** `src/backend/utils/compatibility_layers.ts` builds gogdl's `--wine`, `--no-wine` and `--wrapper` flags (wine/toolkit/crossover: `--wine <bin>` and optional `--wrapper`; proton: `--no-wine` plus `--wrapper '<wrapper> "<bin>" waitforexitandrun'`, or the umu path when umu applies). [VERIFIED: compatibility_layers.ts:80-110 read this session] No Rust port exists (`umu_supported` exists privately in `gamelib-launch/prepare/launch.rs:426` and `gamelib-wine/wine_cmd/command.rs:169`). [VERIFIED: grep this session] **Recommendation:** port it once into `gamelib-launch` (public), with vectors recorded from the TS, before the GOG launch port.

13. **gogdl's launch behaviour differs per OS, which fixes how the game is tracked and killed.** On macOS and Windows gogdl `Popen`s the game and blocks on `process.wait()` (Windows with `shell=True`); on Linux it makes itself a child subreaper (`prctl(36, 1)`) and polls `os.wait3` until every descendant has exited; it prints `Launch command: ...` before starting and ends with `sys.exit(status)`. [CITED: github.com/Heroic-Games-Launcher/heroic-gogdl/blob/main/gogdl/launch.py] So the gogdl process lives as long as the game tree, and the gogdl process is the `SpawnClass::Game` root the 88.2 runner already spawns (`spawnClass: 'game'` in `games.ts:996-1004`); Stop and the Windows kill go through `kill_game_tree`, which on Windows must cover the `cmd.exe` that `shell=True` interposes. [VERIFIED: games.ts read this session; kill_tree.rs:301,649 `pub fn kill_game_tree`]

14. **Comet is a Helper killed at game end (answering D-17).** Today comet is `runner.spawnLongLived(... { id: 'gog-comet' })`, killed explicitly after the gogdl launch returns, and reached by `teardownAll()` at quit, so it already dies with GameLib. [VERIFIED: games.ts:966-1013 read this session] Parity in Rust: `SpawnClass::Helper` (own process group / kill-on-close Job, registered in the `ChildSet`, reaped by the unix reaper if GameLib dies), held by the launch session and killed when the gogdl Game process ends. Making it `Game` would let it outlive GameLib, which D-17 forbids. `--quit` makes comet exit after every client disconnects (`COMET_IDLE_WAIT` controls the wait), a second line of defence. [VERIFIED: `comet --help` of the bundled comet 0.2.0, this session]

15. **The gate file must be authored before any 92 code, and no 92.1 directory exists.** D-02 requires `92.1-HUMAN-UAT.md` before 92's coding. [VERIFIED: ls .planning/phases this session: no `92.1-*` directory] The first 92 plan creates `.planning/phases/92.1-amazon-and-sideloaded-runners/` (slug from the ROADMAP heading) and writes the eight items in the UAT shape, each naming the log line that proves the Rust path ran (the live-gate-contract-authoring standard, `src-tauri/crates/README.md` §7).

16. **Adding a crate to CI breaks a pinned literal.** `meta/__tests__/rustTestWorkflow.test.ts` pins the multi-crate step's name; 90 had to fix it after `gamelib-steamsvc` joined (`c7c323087`). [VERIFIED: git show this session] The plan that adds `gamelib-gog` (and `-cli`) to `.github/workflows/rust-test.yml` must update that test in the same commit.

## Summary

Phase 92 moves everything GOG out of the Node sidecar into Rust: sign-in and sign-out (with the macOS cookie wipe), the library (GOG Galaxy library, gamesdb, API caches, the installed overlay, refresh single-flight), install/update/repair/move/import/uninstall over `gogdl` (with gogdl's progress-line parser and the resume baseline), the Windows setup and elevation path, redistributables, launch (gogdl `launch` as a Game-class process, comet beside it as a Helper, Cyberpunk REDmod deploy, known-fix overrides), cloud saves (`save-sync`, save-path resolution including the Wine-prefix and win32 Documents lookups), playtime sync and its persisted queue, GOG online presence with its keep-alive, achievements and the Linux installer metadata. About 6.1k lines of TS (`storeManagers/gog/` 5.8k with `keepSaves.ts`, which CONTEXT's inventory missed, plus `save_sync.ts` 278). [VERIFIED: wc -l this session]

The work is mostly relocation, not new capability, and the risk is behaviour loss at seams. The single biggest planning fact is that GOG is only one arm of many cross-runner TS paths that 92 does not delete (sidecar handlers, the download manager, the sign-in probe, the safety census, the shortcut resolvers), and the native router cannot split a channel by runner. 92 therefore looks like 90: a new Tauri-free crate, native handlers for the GOG-only channels, a Rust `ManagerHooks` arm for gog, a scheduled TS facade that keeps the cross-runner callers working, and a large Wave 0 re-scheduling of the 51 `deletedBy: 92` rows and the store-mirror cells that the 92/92.1 split invalidated.

**Primary recommendation:** create `gamelib-gog` (+ `gamelib-gog-cli` for capture/replay), depending on `gamelib-launch` (runner, builders, prepare, `ManagerHooks`), `gamelib-proc`, `gamelib-store`, `gamelib-safety`, `gamelib-core`, `gamelib-i18n` and `gamelib-info` (`resolve_runner_bin`); record TS goldens for the families in Validation Architecture first (parsers and runner argv first), then port in the order: binary resolution + runner wrapper + parsers → credentials/sign-in/sign-out → library/refresh/overlay → install/update/repair/move/import/uninstall (+ elevation, redist, setup) → launch (+ comet, presence, playtime) → saves → the shell's composite `ManagerHooks`, native GOG-only channels and boot jobs → the TS facade and the deletions, closing on `gogPortComplete.test.ts`, the amended schedule tests and the Discord gate.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| gogdl / comet process spawning, abort, redaction, kill | Rust domain crate (`gamelib-gog` over `gamelib-launch` runner + `gamelib-proc`) | — | D-17; the 88.2 runner already owns abort, redaction and the Windows Job kill |
| gogdl output parsing (progress, auth JSON, import JSON, info JSON, save-sync timestamp) | Rust domain crate | — | Parsers first, golden-pinned |
| GOG HTTP (galaxy-library, gamesdb, api.gog.com, content-system, remote-config, users, presence, gameplay) | Rust domain crate behind an `Http` port | — | Replay in goldens needs a seam (the `gamelib-humble` `Http` trait precedent) |
| Persisted GOG state (`gog_store/*`, `store_cache/gog_*`) | Rust via `StoreHost` (sole writer) | TS read-only mirrors until the last sync reader | 85 store host; 94 D-24 sole-writer shape |
| Sign-in state and probe verdict for GOG | Rust | TS sign-in probe pass (generic) until 92.1 via one resolver + one-way frame | Headline 6 |
| Login window, cookie census/clear | Tauri shell (`main.rs` cookie ops) | Rust GOG crate through a port trait | The shell owns webviews; the crate stays Tauri-free |
| Launch orchestration | `gamelib-launch` funnel (88.3) | `gamelib-gog` as the gog arm of `ManagerHooks` (composite in the shell) | D-16 |
| Renderer channels (GOG-only) | Native router handlers in the shell | — | 83 D-04 |
| Renderer channels (cross-runner) | Sidecar until 92.1/98 | TS facade → Rust ops | Headline 3 |
| Download queue | TS until 93 | Rust install/update via typed shims | D-12 |
| Renderer UI | unchanged except Discord (already done) | — | D-14 |

## Standard Stack

No new external dependency is needed. Everything below is already in the workspace lockfile or in-repo.

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| gogdl (bundled binary) | 1.3.0 | GOG downloader: `auth`, `import`, `download`/`repair`/`update`, `info`, `launch`, `save-sync`, `save-clear`, `redist`, `lang-match` | Bundled, protocol not reimplemented (REQUIREMENTS Out of Scope) [VERIFIED: `gogdl --version` and `--help` on `public/bin/arm64/darwin/gogdl/gogdl` under a fake HOME, this session] |
| comet (bundled binary) | 0.2.0 | GOG Galaxy communication service for games (`--access-token`, `--refresh-token`, `--user-id`, `--username`, `--quit`, `--from-heroic`) | Bundled; Rust static binary, no spawn tax [VERIFIED: `comet --version` / `--help`, this session] |
| gamelib-launch (in-repo) | workspace | `call_runner`, `RunnerCallArgs`, `OutputSink`, `LogSanitizer::GogAuth`, redaction (`SENSITIVE_FLAGS`), `wine_command`, `wine_path`, `spawn_async`, builders, prepare steps, `ManagerHooks` | 88.x ports; everything the TS GOG manager called through shims [VERIFIED: runner/mod.rs, call_runner.rs, hooks.rs read this session] |
| gamelib-proc (in-repo) | workspace | `SpawnClass`, `spawn_helper*`, `spawn_game_tracked`, `kill_game_tree`, `terminate_group` | Convention 4 [VERIFIED: spawn.rs, kill_tree.rs grep] |
| gamelib-store (in-repo) | workspace | `StoreHost`, `Store::get/set/remove/apply/set_if_unchanged/set_if_still_absent/on_change/rev`, dot-prop paths (`dotpath.rs`) | 85; the only writer of persisted state [VERIFIED: host.rs public API grep] |
| gamelib-safety (in-repo) | workspace | guarded removal and the cross-store known-install check | 82 D-10/D-16; replaces `rustSafety.ts` `checkRemoval`/`guardedRemoveTree` |
| gamelib-info (in-repo) | workspace | `resolve_runner_bin` (alt binary setting, arch fallback, macOS onedir layout, stale-flat-layout error) | Already ports `archSpecificBinary`/`getGOGdlBin`/`getCometBin` [VERIFIED: sysinfo/versions.rs:92-140] |
| reqwest | 0.13.4 (lockfile) | HTTP to GOG endpoints | Shell pin: `default-features = false, features = ["rustls-no-provider"]`, the `query` feature off (axios parity) [VERIFIED: gamelib-humble/Cargo.toml, Cargo.lock] |
| tokio | 1 (lockfile) | async runtime, interval for the presence keep-alive, single-flight | Same as gamelib-humble |
| flate2 | 1.1.9 (lockfile), `features = ["zlib-rs"]` | inflate gen-2 GOG manifests (`createMissingGogdlManifest` uses `unzipSync`) | Already used by gamelib-depot/info/knownfix [VERIFIED: Cargo.toml grep] |
| shlex | 2 (lockfile) | `shlex.split` of launch arguments and `launcherArgs`, `shlex.join` of wrappers | Already a gamelib-launch dependency [VERIFIED: gamelib-launch/Cargo.toml:81] |

### Supporting
| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| serde / serde_json | 1 | DTOs, gogdl JSON | everywhere; keep ordered output through `gamelib_store::json` for store bytes |
| regex | 1, `default-features = false, features = ["std", "perf"]` | the progress-line patterns | spell JS semantics out (the gamelib-info / humble rule) |
| url, percent-encoding | 2 | URL building for GOG endpoints | when a URL takes a user value |
| gamelib-i18n | workspace | dialog and notification text (setup-elevation retry question, mod deploy error) | any user-facing text |
| gamelib-testutil | workspace | `FakeHome` for Rust tests | every Rust test that touches paths |

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| One `gamelib-gog` crate | Split `gamelib-gog` (library/auth) and a `gamelib-runners` shared crate | A shared crate only pays off if 91 and 92.1 also use it; put shared pieces (`getWineFlags`, save-path module, PowerShell literal) in `gamelib-launch` instead |
| An INI crate for `unins###.ini` | A narrow reader for `[InstallSettings] productID` | Only one key is read (`games.ts:1465-1466`); a narrow reader pinned by vectors matching the `ini` npm parse is smaller than a new dependency [ASSUMED: no edge case beyond quoted values matters] |
| Parsing gogdl stdout ad hoc per command | One line-classifier (`[<logger>] <LEVEL>: <message>` on stderr, JSON on stdout) | gogdl logs with `logging.basicConfig(format="[%(name)s] %(levelname)s: %(message)s")` to stderr; JSON results go to stdout [CITED: heroic-gogdl gogdl/cli.py on main] |

**Installation:** none (no new crates or npm packages).

**Version verification:** gogdl 1.3.0 and comet 0.2.0 are the bundled versions on this machine (`public/bin/arm64/darwin`); x64 and win32/linux builds are present under `public/bin/{x64,arm64}/{linux,win32}`. [VERIFIED: find of public/bin this session] Upstream gogdl source was read on `main`, which may be newer than 1.3.0; every format claim taken from it is MEDIUM until the D-05 captures confirm it.

## Package Legitimacy Audit

This phase installs no new external packages. Every Rust crate named above is already in `src-tauri/Cargo.lock` and used by an in-repo crate; no npm package is added (the TS side only loses code).

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| (none new) | — | — | — | — | — | — |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

## Architecture Patterns

### System Architecture Diagram

```
 Renderer (unchanged payloads, D-14)
   │ GOG-only: authGOG, logoutGOG(send), syncGOGSaves, getGOGLinuxInstallersLangs,
   │           getGogdlVersion, get/setPrivateBranchPassword, getGogDiscounts
   │ cross-runner: install, uninstall, repair, moveInstall, importGame, getInstallInfo,
   │           getGameInfo, getDefaultSavePath, syncSaves, refreshLibrary, ...
   ▼
 Tauri shell
   ├─ native_router.rs ──(GOG-only channels)──► gog_dispatch.rs ─┐
   │                                                             │ async entry points, never block_on
   ├─ sidecar relay ──(cross-runner channels)──► Sidecar TS      │
   │        Sidecar TS: handler → managers.library['gog']        │
   │                     = gogRust/ facade (scheduled rows) ─rustInvoke──┤
   │        DM (TS, until 93) → facade.install/update shims ─rustInvoke──┤
   │        signInProbe pass (TS, until 92.1) → gog_probe_session ──────┤
   │                                                             ▼
   ├─ composite ManagerHooks: gog → GogHooks (Rust)   others → SidecarManagerHooks (TS)
   │                                                             │
   ▼                                                             ▼
 gamelib-launch funnel (88.3)  ──launch_facts/launch/sync_saves/ ─►  gamelib-gog (NEW, Tauri-free)
                                 presence/update_gog_playtime/       ├─ bins: resolve gogdl/comet (gamelib-info)
                                 force_uninstall/game_title          ├─ auth: credentials TTL cache + single-flight,
                                                                     │        login(--code), logout (cookie port),
                                                                     │        probe verdict, one-way sign-in frame
                                                                     ├─ library: galaxy library, gamesdb, caches,
                                                                     │        installed overlay, refresh single-flight
                                                                     │        (≤3 passes on a clear), mac-arch sweep
                                                                     ├─ install/update/repair/move/import/uninstall
                                                                     │        → call_runner(gogdl ...) + progress parser
                                                                     │        → setup / redist / elevation (Windows)
                                                                     │        → gamelib-safety guarded removal
                                                                     ├─ launch: prepare (gamelib-launch), wine flags,
                                                                     │        comet (Helper) ─┐ gogdl launch (Game)
                                                                     │                       └ killed when game ends
                                                                     ├─ saves: save-path resolution, save-sync loop
                                                                     ├─ presence (5 min keep-alive, Shutdown token),
                                                                     │        playtime post + persisted queue
                                                                     └─ ports: Http, CookiePort, SignInSink, Emitter,
                                                                              Dialogs, KnownInstalls
                                                                     │
                                                                     ▼
                                                    StoreHost (gog_store/*, store_cache/gog_*)
                                                    ──changed──► TS read-only mirrors (until last reader)
                                                    gogdl config dir (heroic_gogdl/manifests, gog-support)
```

### Recommended Project Structure
```
src-tauri/crates/gamelib-gog/            # NEW; Tauri-free; no keyring; no env reads
├── src/
│   ├── lib.rs           # OPS table, dispatch (catch_unwind), async entry points
│   ├── ctx.rs           # GogCtx: paths (deriveGogPaths), platform, clock, ports
│   ├── ports.rs         # Http, CookiePort, SignInSink, Emitter, Dialogs, KnownInstalls
│   ├── bins.rs          # gogdl/comet resolution over gamelib_info::resolve_runner_bin
│   ├── runner.rs        # runRunnerCommand: --auth-config-path, GOGDL_CONFIG_PATH, call_runner
│   ├── parse/           # progress.rs, auth.rs, import.rs, info.rs, savesync.rs (one per gogdl output)
│   ├── auth.rs          # credentials TTL cache + single-flight, login, logout, user details, probe
│   ├── library.rs       # refresh, caches, overlay, getInstallInfo, updates, builds/meta, Linux installers
│   ├── install.rs       # install/update/repair/move/import/uninstall, keepSaves plan, resume baselines
│   ├── setup.rs, redist.rs, elevation.rs   # Windows (and Wine-hosted) setup, redistributables, UAC
│   ├── launch.rs        # gog arm of ManagerHooks: launch, comet, REDmod, known-fix overrides
│   ├── saves.rs         # getDefaultGogSavePaths + syncSaves
│   ├── presence.rs, playtime.rs, achievements.rs
│   └── hooks.rs         # GogHooks: impl gamelib_launch::hooks::ManagerHooks for runner gog
├── tests/
│   ├── golden_*.rs      # one per family; each prints "compared N floor N"
│   └── fixtures/golden/<family>/{case.json | cases.json + expected/, MANIFEST.json, deltas.json}
│   └── fixtures/transcripts/<command>/<case>.json   # redacted real captures, with gogdl version
src-tauri/crates/gamelib-gog-cli/        # capture/replay driver (the -cli recipe)
src-tauri/src/gog_dispatch.rs            # native handlers + rustInvoke ops; ports implemented by the shell
src/backend/storeManagers/gogRust/       # scheduled TS facade (LibraryManager/Game over rustInvoke)
src/backend/testUtils/gogOracle/harness.ts            # copy of steamServicesOracle/harness.ts shape
src/backend/__tests__/gogPortComplete.test.ts, gogShimSchedule.test.ts, discordPresenceAbsent.test.ts
.planning/phases/92.1-amazon-and-sideloaded-runners/92.1-HUMAN-UAT.md   # written first (D-02)
```

### Pattern 1: Oracle goldens recorded from the TS, replayed in Rust
**What:** copy `src/backend/testUtils/steamServicesOracle/harness.ts`: write mode `GAMELIB_WRITE_GOG_GOLDEN=1` (TS only), fresh `createFakeHomeProfile()` per case, `TZ=UTC`, pinned clock, a scripted `requestRustInvoke` in which `RUST_LAUNCH_RUNNER_CALL` replies are fed from the redacted real transcripts, every other channel recorded as a `rust` entry; families write `golden/<family>/<case>.json`, `MANIFEST.json {count, floor}`, `deltas.json`. [VERIFIED: steamServicesOracle/harness.ts:1-80 header read this session] Runner-command goldens record argv, env, the redacted log line and the streamed line sequence (88 D-14). Oracle tests are write-once recorders deleted with their TS.
**When to use:** every GOG behaviour before porting it.

### Pattern 2: The GOG arm of `ManagerHooks`, composed in the shell
**What:** `gamelib-gog::GogHooks` implements `gamelib_launch::hooks::ManagerHooks` for `RunnerName::Gog` (`game_title`, `force_uninstall`, `launch_facts`, `launch`, `sync_saves`, `set_presence`, `clear_presence`, `update_gog_playtime`, `wine_settings_write`). The shell builds a composite that routes `RunnerName::Gog` to `GogHooks` and every other runner to the existing `SidecarManagerHooks`. [VERIFIED: hooks.rs trait and default bodies; launch_dispatch.rs:220-330 `SidecarManagerHooks`] `update_gog_playtime` takes no runner argument, so it routes to `GogHooks` unconditionally. Dependency direction stays `gamelib-gog → gamelib-launch`.
**When to use:** the funnel's per-runner calls for gog. 92.1 adds nile and sideload arms and deletes `SidecarManagerHooks` and the TS channel.

### Pattern 3: Rust calls the runner directly, with a Rust sink
**What:** `gamelib_launch::runner::call_runner::call_runner(ctx, RunnerCallArgs, host, sink: Arc<dyn OutputSink>)` never fails (error/abort are fields of `ExecResult`), drops empty parts, joins identical in-flight runs, and takes `spawn_class`, `abort_id`, `log_sanitizer`, `skip_error_handler`, `log_targets`, `env`, `wrappers`. [VERIFIED: call_runner.rs:59-184, 861-900] The GOG crate's `runRunnerCommand` prepends `--auth-config-path <userData>/gog_store/auth.json` and sets `GOGDL_CONFIG_PATH=<appFolder>/gogdlConfig` (the parent of `heroic_gogdl`) [VERIFIED: library.ts:1734-1755 and constants.ts:11-16 read this session], and feeds a sink that runs the progress parser.
**Note:** joiners of an identical in-flight run get no output (`user.ts:114-118` comment), which is why credentials use one single-flight; keep that.

### Pattern 4: Ports for everything the crate cannot own
**What:** traits the shell implements (the `gamelib-steamsvc/src/ports.rs` and `gamelib-humble/src/{http,ctx}.rs` precedents): `Http` (scripted in goldens), `CookiePort` (`cookies_for_domain`, `clear_cookies` over the shell's `STORE_LOGOUT_COOKIE_DOMAINS` path, macOS only, label `gog-cookie-clear-no-window`), `SignInSink` (one-way frame), `Emitter` (`pushGameToLibrary`, `gameStatusUpdate`, `progressUpdate`, `refreshLibrary`), `Dialogs` (setup retry, REDmod error, launch-aborted), `KnownInstalls` (cross-store census input for guarded removal). [VERIFIED: trait list grep in gamelib-steamsvc/gamelib-humble this session]
**Known-installs during 92:** the cross-runner `uninstall`/`moveInstall` channels stay on the sidecar until 92.1, so the facade gathers `collectKnownInstalls(deps)` TS-side and passes it with the call (the 94 `resolver` shape with `inputs`); 92.1 replaces it with a Rust census.

### Pattern 5: Scheduled TS facade and survivor rows
**What:** one `gogShimSchedule.test.ts` (the `steamServicesShimSchedule.test.ts` shape: `shape` shim / resolver / view / listener / relocated, `channel`, `callers`, `deletedBy` integer or a ROADMAP-declared decimal). One typed `requestRustInvoke` per member (the 86 shape rule). Install/update rows carry `deletedBy: 93` (D-12); cross-runner rows 92.1; `refresh` 98; the sign-in listener and probe resolver 92.1.

### Anti-Patterns to Avoid
- **A Rust op that calls back into TS** (to reach `signIn.outcomes`, `collectKnownInstalls`, the TS dialogs). Use a one-way frame or pass the TS-only input in with the call.
- **A native handler for a cross-runner channel that forwards nile/sideload to the sidecar.** That is the forbidden fallback (83 D-04).
- **Re-creating `GOGLibraryManager`/`GOGGame` as "thin" classes with logic.** The facade forwards; logic lives in Rust.
- **`block_on` inside a native handler** (90 Headline 7): expose `async` entry points and await them.
- **Mixing a fix into a parity diff** (D-13): D-09 and D-10 are their own commits with `deltas.json` entries.
- **Reading the operator's real `gog_store` during capture** except through scratch copies (D-05, D-18).

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Spawning gogdl/comet, abort, in-flight join, PowerShell wrapper, credential redaction, Windows game-tree kill | A GOG-specific spawner | `gamelib_launch::runner::call_runner` + `gamelib_proc` (`spawn_helper*`, `kill_game_tree`) | 88.2 already matches TS byte-for-byte on 93 runner and the redaction goldens |
| Locating gogdl/comet | A new path rule | `gamelib_info::sysinfo::versions::resolve_runner_bin` (`altGogdlBin`, `altCometBin`, onedir on macOS) | Same rule as `archSpecificBinary`, golden-pinned in `golden_sysinfo.rs` |
| Token-bearing log lines | A second sanitizer | `LogSanitizer::GogAuth` (keys `access_token`, `session_id`, `refresh_token`, `user_id`) + `SENSITIVE_FLAGS` (`--code`, `--token`, `--code-verifier`, `--password`, `--serial`, `--client-id`, `--access-token`, `--refresh-token`) | [VERIFIED: sanitize.rs:28-45, redact.rs:26-35 read this session]; D-10 changes the sanitizer in place |
| Destructive removal (uninstall, move cleanup, keep-saves plan) | `remove_dir_all` with checks | `gamelib-safety` guarded removal and protected roots | Phase 82 rules, `src-tauri/crates/README.md` §2b |
| Persisted JSON writes | `serde_json::to_writer` to the file | `StoreHost` + `gamelib_store::json` (ordered) | key order and atomic writes; the host is the only writer |
| Dot-notation keys (`saveTimestamps` `${id}.${name}`) | String concatenation into a flat key | `gamelib-store` `dotpath.rs` (dot-prop 6 semantics) | `syncStore.set('<id>.<name>', ts)` nests in the TS store [VERIFIED: games.ts:1148,1172-1175; dotpath.rs header] |
| Wine prefix path translation | Ad-hoc `winepath` calls | `gamelib-launch` `wine_path` / `getWinePath` | already ported with the empty-answer rule (D-12a done) |
| Engine selection for setup and launch | A GOG engine rule | `gamelib-engine` launch-engine step (`runLaunchEngineStep` is already Rust) | 87 |
| PowerShell literals | A new escaper | make `call_runner.rs` `powershell_literal` public and reuse | one implementation of the five-quote doubling |

**Key insight:** almost every primitive GOG needs was ported by 85-88.3 for this moment; what is new in 92 is the GOG domain logic, its HTTP, and the seams. Building a parallel primitive is the main way to diverge from the goldens.

## Runtime State Inventory

This is a migration of ownership, not a rename; file names, keys and bytes stay the same (rollback to a released build must still read them).

| Category | Items Found | Action Required |
|----------|-------------|------------------|
| Stored data | `<userData>/gog_store/{config.json, installed.json, saveTimestamps.json, privateBranches.json, auth.json}`; `<userData>/store_cache/{gog_library, gog_api_info, gog_achievements, gog_install_info, gog_playtime_sync_queue}.json`; `<appFolder>/gogdlConfig/heroic_gogdl/{manifests/<id>, gog-support/<id>}`; `<toolsPath>/redist/gog/.gogdl-redist-manifest`; per-game `GamesConfig/<id>.json` [VERIFIED: stores.ts, constants.ts read; operator profile listing] | Code edit only: Rust writes the same files through `StoreHost` (byte-compatible). No data migration. `auth.json` is written by gogdl itself (ext), never by GameLib except the delete on sign-out |
| Live service config | GOG presence state on presence.gog.com (set on boot/launch, deleted at quit or when `disableGOGPresence` flips); playtime sessions posted to gameplay.gog.com | None to migrate; the Rust presence must DELETE at quit within the exit budget as TS does at `utils.ts` quit path |
| OS-registered state | None: GOG elevation runs transient `Start-Process -Verb RunAs`, nothing registered. [VERIFIED: windowsElevation.ts read] | None |
| Secrets/env vars | GOG tokens live in gogdl's `auth.json` (plaintext JSON, owned by gogdl), not the keyring; `GOGDL_CONFIG_PATH` env on every gogdl call; private-branch passwords in `gog_store/privateBranches.json` (plaintext, existing) | None renamed. No new Keychain slot (no prompt risk for GOG) |
| Build artifacts | Sidecar bundle (`build:sidecar`, SEA) shrinks; `public/bin/*/{gogdl,comet}` unchanged; knip baseline and IPC snapshot regenerate | Rebuild sidecar after the TS deletion (memory: tauri dev does not rebuild the sidecar); regenerate `ipcSchemaSnapshot.json` and `nativeChannels.json` vectors |

## Common Pitfalls

### Pitfall 1: Deleting a store mirror that a synchronous TS reader still uses
**What goes wrong:** the download manager (`downloadqueue.ts:335,502`), `knownInstalls.getListOfGames` and the probe's `isLoggedIn` read GOG state synchronously; an async shim cannot serve them.
**Why it happens:** the 82 table schedules every GOG mirror at 92 without the 92/92.1 split and the surviving cross-runner readers.
**How to avoid:** Headline 5's split; keep `gog_library`, `gogInstalledGamesStore`, `gogConfigStore` as read-only mirrors with Rust as sole writer.
**Warning signs:** `storeMirrorSchedule.test.ts` green while a jest suite for `downloadqueue` reads `undefined` game info.

### Pitfall 2: The installed overlay lives in two places
**What goes wrong:** `gog_library.json` persists entries without install data, and both the TS library (`getListOfGames`, `getInstallAndGameInfo`) and the renderer (`loadGOGLibrary`) re-join `installed.json` by `appName === app_name`. A Rust library that pushes un-overlaid entries, or a mismatched id type, shows games as not installed (the D-09 symptom).
**How to avoid:** Rust overlays on every read and push; keep `appName` a string; golden the overlay including a numeric-looking id.

### Pitfall 3: gogdl's progress is per-message and relative to remaining bytes
**What goes wrong:** gogdl logs progress through the `PROGRESS` logger as separate messages (`= Progress: {pct:.02f} {written}/{total}, Running for: hh:mm:ss, ETA: hh:mm:ss`, `= Downloaded: {x:.02f} MiB, Written: ...`, ` + Download\t- {x:.02f} MiB/s (raw) / ...`, ` + Disk\t- {x:.02f} MiB/s (write) / ...`), and after a resume the percent restarts at 0 against the remaining total. [CITED: heroic-gogdl gogdl/dl/progressbar.py on main] The TS accumulates fields across chunks in `tmpProgress` and emits only when all five are set, then resets; the resume baseline folds earlier bytes back in. [VERIFIED: games.ts:346-420, resumeProgress.ts]
**How to avoid:** port the accumulator, the exact regexes (Code Examples) and `createGogResumeBaselines` as they are; golden with chunk boundaries that split lines.

### Pitfall 4: StoreHost has no in-memory batch or clear generation
**What goes wrong:** the TS refresh's race fix depends on `CacheStore.use_in_memory()`/`commit()`/`discard()` and `clearGeneration`. [VERIFIED: library.ts:555-760] `StoreHost` exposes `get/set/remove/apply/set_if_unchanged/set_if_still_absent/on_change/rev`, no batch mode. [VERIFIED: host.rs grep]
**How to avoid:** build the batch in Rust memory and write once at the end; detect a clear that landed mid-pass through an `on_change` subscription (a clear op) or a `rev()`/generation counter the crate keeps for the two caches; keep "at most 3 passes" and "one pass in flight" exactly. Golden the three recorded cases (`race`, `mid-batch clear`, `joined refresh`).

### Pitfall 5: Comet tokens and account identifiers in argv and logs
**What goes wrong:** comet takes `--access-token`/`--refresh-token`/`--user-id`/`--username` on argv (visible to `ps`); its output may echo tokens, which TS redacts with split/join of the two token strings before writing the comet log. [VERIFIED: games.ts:96-104, 966-990]
**How to avoid:** route comet's argv through the runner redaction (`--access-token`/`--refresh-token` are in `SENSITIVE_FLAGS`) and keep the literal-substring redaction of both tokens on its stdout/stderr; do not log `--user-id`/`--username` values in fixtures (redaction tooling, D-05).

### Pitfall 6: Save timestamps and the empty-stdout case
**What goes wrong:** `save-sync` writes the new timestamp to stdout with no newline on success, `print()`s the old `--ts` on a refused preference, transfers nothing on CONFLICT, and exits 0 on per-file upload/download errors. [CITED: heroic-gogdl gogdl/saves.py on main] The TS stores `res.stdout.trim()` under `${id}.${location.name}` whenever stdout is non-empty, even on `res.error`. [VERIFIED: games.ts:1165-1175]
**How to avoid:** copy exactly (D-13); file "a refused or failed sync still advances or rewrites the timestamp" as a todo if the goldens show it, rather than fixing it in the port.

### Pitfall 7: Unresolved save-path variables reaching gogdl
**What goes wrong:** a known variable with no resolved folder (win32 `DOCUMENTS` when the registry read fails) must leave the location out; an unknown variable is inserted literally with a warning. [VERIFIED: save_sync.ts:131-278 read this session] `<?INSTALL?>`, `SAVED_GAMES`, `APPLICATION_DATA_LOCAL(_LOW)`, `APPLICATION_DATA_ROAMING`, `APPLICATION_SUPPORT`, `DOCUMENTS` map differently for native vs Wine; non-native paths go through `getWinePath`, native ones through `getShellPath` + `realpath`.
**How to avoid:** port the variable map and the three branches with goldens per platform (D-04: Wine-prefix resolution proven by goldens only).

### Pitfall 8: Windows elevation quoting is not the runner's quoting
See Headline 11. A wrong wrap breaks `unins000.exe` paths with spaces or turns a GOG-supplied string into PowerShell code (the 261120-uzn incident class).

### Pitfall 9: Boot work and exit work
**What goes wrong:** boot runs the GOG library `init()` (refresh, missing-manifest restore, redist check, mac-arch sweep), the user-details reconcile, the playtime queue drain and presence; quit deletes presence. Unbounded HTTP at boot or a presence DELETE without a bound breaks the Rust shutdown contract.
**How to avoid:** each boot job holds a Registrant while in flight and watches `global().token()`; HTTP has timeouts; the refresh's 3-pass bound stays; the quit-time presence DELETE runs as a drain within `ExitBudget::DEFAULT` (3.5 s drain budget) and is abandoned, not joined, on overrun. The 5-minute keep-alive is a tokio interval that stops on the Shutdown token. [CITED: gamelib-conventions "The Rust shutdown contract"]

### Pitfall 10: Captures leak identity
**What goes wrong:** the sidecar wrote real GOG `userId`/`username`/`galaxyUserId` into scratch logs twice (260912-e6k, 260913-901). [CITED: gamelib-conventions "Fake-HOME isolation"]
**How to avoid:** the D-05 capture arm works on scratch copies under the session scratchpad, registers every capture with the fake-profile handle for disposal, redacts before commit, and a test greps committed fixtures for the capture machine's known identifiers (D-05).

### Pitfall 11: `folder_name` is empty for Windows titles
**What goes wrong:** `install()` errors with "game info folder is undefined in GOG install" when `folder_name` is empty; the operator's two Windows titles carry `folder_name: ''` in the cached library. [VERIFIED: games.ts:543-549; operator data inspection]
**How to avoid:** golden the case; do not "fix" it in the port (file a todo if live evidence shows installs failing).

## Code Examples

Verbatim TS to port (read this session).

### gogdl progress regexes (`games.ts:351-392`, `resumeProgress.ts`)
```ts
// Source: src/backend/storeManagers/gog/games.ts (read this session)
data.match(/Progress: (\d+\.\d+) /m)        // percent
data.match(/ETA: (\d\d:\d\d:\d\d)/m)         // eta
data.match(/Downloaded: (\S+) MiB/m)         // bytes -> `${m[1]}MB`
data.match(/Download\t- (\S+.) MiB/m)        // downSpeed
data.match(/Disk\t- (\S+.) MiB/m)            // diskSpeed
// src/backend/storeManagers/gog/resumeProgress.ts
const PROGRESS_RE = /Progress: (\d+\.\d+) (\d+)\/(\d+)/m
```

### gogdl launch argv (`games.ts:829-844`)
```ts
// Source: src/backend/storeManagers/gog/games.ts (read this session)
const commandParts = [
  'launch',
  gameInfo.install.install_path,
  ...exeOverrideFlag,
  gameInfo.app_name === '1423049311' &&
  gameInfo.install.cyberpunk?.modsEnabled
    ? '1597316373'
    : gameInfo.app_name,
  ...wineFlag,
  '--platform',
  gameInfo.install.platform.toLowerCase(),
  ...shlex.split(launchArgumentsArgs),
  ...knownFixArgs,
  ...shlex.split(gameSettings.launcherArgs ?? ''),
  ...args
]
```
Known-fix `launchArgs` starting with `--` are dropped (gogdl would read them as its own options), and exe precedence is altExe > user `targetExe` > known-fix `exeOverride` > default. [VERIFIED: games.ts:714-752]

### Comet argv (`games.ts:970-990`)
```ts
// Source: src/backend/storeManagers/gog/games.ts (read this session)
comet = this.deps.runner.spawnLongLived(
  join(path.dir, path.bin),
  [
    '--access-token', cometCredentials.access_token,
    '--refresh-token', cometCredentials.refresh_token,
    '--user-id', cometCredentials.user_id,
    '--username', userData.username,
    '--quit'
  ],
  { id: 'gog-comet', onStdout: ..., onStderr: ... }
)
```
Comet starts only when `userData.username` is set and `experimentalFeatures?.cometSupport !== false` and all three credential fields are present; otherwise it logs `Comet not started: GOG credentials unavailable (offline or signed out); Galaxy features disabled for this session`. [VERIFIED: games.ts:948-965]

### save-sync argv and timestamp key (`games.ts:1141-1175`)
```ts
// Source: src/backend/storeManagers/gog/games.ts (read this session)
const commandParts = [
  'save-sync',
  location.location,
  this.id,
  '--os',
  gameInfo.install.platform,
  '--ts',
  this.deps.stores.gog.syncStore.get(`${this.id}.${location.name}`, '0'),
  '--name',
  location.name,
  arg
]
// ... if (res.stdout) syncStore.set(`${this.id}.${location.name}`, res.stdout.trim())
```
`arg` is `--skip-upload` (before launch) or `--skip-download` (after), the `SyncDirection::flag()` values in `hooks.rs`. [VERIFIED: hooks.rs SyncDirection]

### GOG paths (`constants.ts:8-18`)
```ts
// Source: src/backend/storeManagers/gog/constants.ts (read this session)
const gogdlConfigPath = join(paths.appFolder, 'gogdlConfig', 'heroic_gogdl')
return Object.freeze({
  gogdlConfigPath,
  gogSupportPath: join(gogdlConfigPath, 'gog-support'),
  gogRedistPath: join(paths.toolsPath, 'redist', 'gog'),
  gogdlAuthConfig: join(paths.userData, 'gog_store', 'auth.json')
})
```

### The Rust sanitizer D-10 changes (`sanitize.rs:28-45`)
```rust
// Source: src-tauri/crates/gamelib-launch/src/runner/sanitize.rs (read this session)
pub enum LogSanitizer {
    GogAuth,
    NileAuth,
}
impl LogSanitizer {
    pub fn keys(self) -> [&'static str; 4] {
        match self {
            LogSanitizer::GogAuth => ["access_token", "session_id", "refresh_token", "user_id"],
            LogSanitizer::NileAuth => ["url", "code_verifier", "serial", "client_id"],
        }
    }
}
```
D-10 (gog arm in 92): redact these keys at any depth and stop adding a key a line never carried; the TS recorder was deleted in 88.2-24, so the change is recorded only as a `golden/redaction/deltas.json` entry (the vectors `sanitize-gog-nested-objects`, `sanitize-gog-some-keys-absent`, `sanitize-gog-no-token-keys` stay byte-identical and the replay compares the new output), the shape of the existing `repeated-flag-equals-form-and-credential-env-redacted` delta. [VERIFIED: redaction/deltas.json read this session; todo file names the vectors] Note `sanitize.rs:530` currently has a test named `a_nested_token_is_left_...` that the change must flip.

### gogdl command surface actually used by GameLib
`auth --code <code>` (login), `auth` (credentials refresh, single-flight), `import <path>`, `download <id> --platform <p> --path <dir> --support <gogSupport>/<id> (--with-dlcs --dlcs a,b | --skip-dlcs) --lang <l> [--build b] [--branch b] [--max-workers n] [--password p]`, `repair ...`, `update ...`, `info <id> ...`, `launch <path> <id> ...`, `save-sync <path> <id> --os <p> --ts <ts> --name <n> --skip-upload|--skip-download`, `redist --ids ... --path ...`. Not used: `save-clear`, `lang-match`. Every call is prefixed with `--auth-config-path <auth.json>`. [VERIFIED: grep of the gog TS and `gogdl <cmd> --help`, this session]

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| GOG manager in the Node sidecar calling Rust primitives through shims (88.x) | GOG domain in a Rust crate, TS facade for cross-runner callers | this phase | The funnel's gog calls stay in-process |
| Discord presence (`@xhayper/discord-rpc`) | none; toggle removed, key retired | 88.1 (client), quick 261128-tpe (toggle) | SC2 needs only the gate test and the record |
| Renderer re-requesting GOG on an empty cache | backend single-flight, bounded 3-pass refresh | quick 261129-cn6/cn7 | Parity target, not a delta |
| `--from-heroic` comet mode | token mode from GameLib's own credentials | quick 261110-vdk | Comet needs the credential cache in Rust |

**Deprecated/outdated:**
- `.planning/research/ARCHITECTURE.md` (Electron-era) process model: do not use for this phase (CLAUDE.md "Architecture").

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | Upstream gogdl `main` source matches the bundled 1.3.0 for progress, save-sync and launch behaviour | Pitfalls 3, 6; Headline 13 | Parser regexes or the save-sync timestamp rule differ; the D-05 captures settle it before porting |
| A2 | gogdl's log lines are identical across OSes apart from paths (Python `logging` on every OS), so Windows/Linux replay = Mac captures with paths rewritten | Validation (D-05) | A Windows-only line (elevation, redist, `shell=True`) is missed until Phase 99 |
| A3 | A narrow `[InstallSettings] productID` reader matches the `ini` npm parse for real `unins###.ini` files | Alternatives | A DLC uninstall is skipped on update; golden with a real `.ini` if one is available |
| A4 | The live "Racine not installed" was an overlay/push timing problem, not persisted data | Headline 9 | The Rust reconcile might not cover the real cause; gate item 3 is the proof |
| A5 | Users decide SC3 "by name" and D-12 "GOG-only channels native" as they did for 90 | Headlines 2, 3 | If refused, 92 must absorb 92.1's nile/sideload channel work or the router gains per-runner routing |
| A6 | `kill_game_tree` on Windows covers the `cmd.exe` that gogdl's `shell=True` interposes | Headline 13 | A Stop leaves the game running on Windows; checked live only in Phase 99 |

## Open Questions

1. **Does 91 execute before 92?** What we know: ROADMAP says 92 depends on 91, 91 is unplanned. Recommendation: plan 92's Wave 0 to build the shared pieces (composite hooks, `getWineFlags`, save-path module, oracle/redaction tooling) in `gamelib-launch`/`testUtils` if absent at HEAD, so order does not matter; ask the user which runs first.
2. **SC3 and D-12 readings (Headlines 2, 3).** Recommendation: "by name" plus "GOG-only channels native"; confirm with the user before planning, as 90 did (90 D-23/D-24).
3. **Sign-in probe ownership (Headline 6).** Recommendation: probe pass to 92.1; GOG sign-in state Rust-owned in 92 with a one-way frame and a resolver. Needs the user's ruling (extends 92.1, amends the 82 table).
4. **D-08's schema-key clause (Headline 7).** Recommendation: keep `discordRPC` declared as retired; the gate test is the remaining deliverable.
5. **`save_sync.ts` legendary arm.** Recommendation: if 91 has not ported it, 92 ports the legendary save-path resolution into the shared module too (it calls `legendary sync-saves --skip-upload --skip-download --accept-path` and re-reads `installed.json`), or leaves `save_sync.ts` with only that arm as a scheduled survivor deleted by 91. Decide with Q1.
6. **Mac-arch recovery for GOG (`macArchStore: 92`).** Recommendation: port the GOG side of `checkInstalledMacArch`/`scheduleMacArchSweep`/`offerWindowsReinstall` over `gamelib-steampoll`'s Mach-O probe; delete the mirror only when legendary's use is also gone.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| cargo / rustc | Rust crate, tests | ✓ | 1.99.1 | — |
| node | jest, oracle harness | ✓ | v22.23.4 | — |
| pnpm | scripts | ✓ | 10.28.0 | — |
| gogdl (bundled, arm64 darwin) | captures, oracle | ✓ | 1.3.0 | x64 builds present |
| comet (bundled, arm64 darwin) | captures | ✓ | 0.2.0 | — |
| Operator's signed-in GOG profile (scratch copy) | D-03/D-05 captures | ✓ (profile present: `gog_store/auth.json`, `config.json`) | — | synthetic, labelled |
| A throwaway GOG title with cloud saves | D-03 | operator picks | — | none (operator decision) |
| Windows / Linux hosts | real gogdl output, UAC | ✗ (Phase 99) | — | golden replay on three-OS CI (D-15) |
| GitHub Actions three-OS matrix | CI proof | ✓ (`rust-test.yml` windows/macos/ubuntu) | — | — |

**Missing dependencies with no fallback:** none for 92 (real Windows/Linux output is deferred by D-15).
**Missing dependencies with fallback:** Windows/Linux live behaviour → golden replay.

## Validation Architecture

### Test Framework
| Property | Value |
|----------|-------|
| Framework | jest (projects `src/backend`, `src/common`, `src/frontend`, `src/preload`, `meta`, `relay`) and `cargo test` |
| Config file | `jest.config.js`; `src-tauri/Cargo.toml` workspace; `.github/workflows/rust-test.yml` |
| Quick run command | `cd src-tauri && cargo test -p gamelib-gog` and `npx jest src/backend/testUtils/gogOracle` |
| Full suite command | `cd src-tauri && cargo test -p gamelib-gog -p gamelib-gog-cli -p gamelib-launch && cargo test --bin gamelib-shell` then `pnpm codecheck && npx jest src/backend src/common meta && pnpm planning-gates` |

### Phase Requirements → Test Map
| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| STO-02 | gogdl output parsers (progress, auth, import, info, save-sync, launch line) match real captures | unit/golden | `cargo test -p gamelib-gog --test golden_parsers` | ❌ Wave 0 |
| STO-02 | runner argv/env/redacted line/stream per command (auth, import, download, repair, update, info, launch, save-sync, redist) | golden | `cargo test -p gamelib-gog --test golden_runner` | ❌ Wave 0 |
| STO-02 | sign-in, credentials TTL + single-flight, probe verdict, sign-out order incl. cookie census | golden | `cargo test -p gamelib-gog --test golden_auth` | ❌ Wave 0 |
| STO-02 | library refresh (single-flight, ≤3 passes on a clear, keep cache on all-failed), overlay, D-09 reconcile delta | golden | `cargo test -p gamelib-gog --test golden_library` | ❌ Wave 0 |
| STO-02 | install/update/repair/move/import/uninstall incl. keep-saves plan, guarded removal, setup failure withdrawal | golden | `cargo test -p gamelib-gog --test golden_install` | ❌ Wave 0 |
| STO-02 | Windows elevation statements, batching, retry; quoting vectors | unit | `cargo test -p gamelib-gog elevation` | ❌ Wave 0 (port `windowsElevation.test.ts`, `setupElevation.win32.test.ts`) |
| STO-02 | launch argv, wine flags, comet start/skip/kill, REDmod, known-fix precedence | golden | `cargo test -p gamelib-gog --test golden_launch` | ❌ Wave 0 |
| STO-02 | save-path resolution (native, Wine, win32 Documents failure) and save-sync loop | golden | `cargo test -p gamelib-gog --test golden_saves` | ❌ Wave 0 |
| STO-02 | presence keep-alive and quit DELETE within budget; playtime post and queue drain | unit | `cargo test -p gamelib-gog presence playtime` | ❌ Wave 0 |
| STO-02 | composite ManagerHooks routes gog to Rust, others to sidecar | unit | `cargo test --bin gamelib-shell hooks` | ❌ Wave 0 |
| STO-02 | native GOG-only channels: Args vectors, router keys equal `nativeChannels.json` | unit | `cargo test --bin gamelib-shell native_router` + `pnpm -s check:ipc-contract` | ✅ (extend) |
| STO-02 | D-10 sanitizer at any depth, no added keys | golden | `cargo test -p gamelib-launch --test golden_redaction` | ✅ (add delta) |
| STO-02 | fixtures carry no capture-machine identifier; each records gogdl version | unit | `npx jest src/backend/__tests__/gogFixtureRedaction.test.ts` | ❌ Wave 0 |
| STO-02 (SC3) | gog TS, `save_sync`, GOG-only registrations deleted; forbidden symbols absent | gate | `npx jest src/backend/__tests__/gogPortComplete.test.ts` | ❌ Wave 0 |
| STO-02 | survivors scheduled with valid `deletedBy` (incl. 92.1) | gate | `npx jest src/backend/__tests__/gogShimSchedule.test.ts src/backend/__tests__/engineWineShimSchedule.test.ts src/backend/__tests__/humbleShortcutsShimSchedule.test.ts src/backend/__tests__/infoShimSchedule.test.ts src/backend/__tests__/launchPortComplete.test.ts src/backend/__tests__/storeMirrorSchedule.test.ts` | ✅ (amend) + ❌ new |
| SC2 | Discord client dependency or toggle cannot return | gate | `npx jest src/backend/__tests__/discordPresenceAbsent.test.ts` | ❌ Wave 0 |
| CI | new crate in the multi-crate step | gate | `npx jest meta/__tests__/rustTestWorkflow.test.ts` | ✅ (amend) |
| Gate | operator round trip (92.1 gate, D-02) | manual | `92.1-HUMAN-UAT.md` items 1-5, 8 | ❌ Wave 0 (authored first) |

### Golden families to record from the TS before porting (Wave 0)
`parsers` (from the D-05 transcripts), `runner` (argv per command and platform), `auth`, `library`, `install`, `elevation` (vectors), `launch`, `saves`, `presence_playtime`, `hooks` (the TS `answerFunnelHook` replies for gog), `facade` (the TS manager's answers the facade must keep for the cross-runner callers). Each `MANIFEST.json` has a floor; each replay prints `compared N floor N` (vacuous-pass guard, 82 D-05).

### Sampling Rate
- **Per task commit:** the crate's affected `--test golden_*` plus the jest file the task touched, plus `npx prettier --check <exact non-ignored paths>`.
- **Per wave merge:** `cargo test -p gamelib-gog -p gamelib-launch`, `cargo test --bin gamelib-shell`, `pnpm codecheck`, all schedule tests, `pnpm planning-gates`.
- **Phase gate:** full suite green on the three-OS CI matrix before `/gsd-verify-work`; no signed build in 92 (D-02).

### Wave 0 Gaps
- [ ] `.planning/phases/92.1-amazon-and-sideloaded-runners/92.1-HUMAN-UAT.md`: eight items, written before any code (D-02)
- [ ] Re-schedule table for the 51 `deletedBy: 92` rows + 92.1 support in three tests (Headline 4)
- [ ] `82-STATE-OWNERSHIP.md` amendment + `storeMirrorSchedule.test.ts` (Headline 5, the gog-runtime presence note, Headline 10)
- [ ] `src/backend/testUtils/gogOracle/harness.ts` and the D-05 capture arm with redaction + identifier-leak test
- [ ] `src-tauri/crates/gamelib-gog` (+cli) skeleton, `rust-test.yml` entry, `rustTestWorkflow.test.ts` literal
- [ ] Shared `gamelib-launch` additions if 91 has not landed: public `powershell_literal`, `wine_flags`, composite hooks helper, save-path module
- [ ] `discordPresenceAbsent.test.ts` with a planted-violation self-test

## Security Domain

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication | yes | gogdl's OAuth code exchange (`auth --code`); tokens stay in gogdl's `auth.json`; sign-out deletes it and clears GOG cookies (macOS) |
| V3 Session Management | yes | credential TTL cache cleared on sign-out; probe verdict fenced by a sign-in epoch |
| V4 Access Control | no | local desktop app |
| V5 Input Validation | yes | native handler `*Args::from_args` with `deny_unknown_fields` and `nativeChannels.json` vectors; gogdl JSON parsed with typed serde and refusal on mismatch (`import` app-id check, 260907-ppy) |
| V6 Cryptography | no | none hand-rolled; TLS via the shell's rustls provider |
| V7 Errors and Logging | yes | `LogSanitizer::GogAuth` (D-10 at any depth), `SENSITIVE_FLAGS` argv redaction, comet token substring redaction, never log gogdl stdout from `auth` on a parse failure (length only, `user.ts:186-200`) |
| V12 Files and Resources | yes | `gamelib-safety` guarded removal for uninstall/move/keep-saves; save-path variables never guessed |

### Known Threat Patterns for this stack

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Token in a log line (nested JSON, comet echo, `--password` for private branches) | Information disclosure | D-10 sanitizer; runner redaction; comet substring redaction; fixture identifier-leak test |
| PowerShell code injection via GOG-supplied strings in elevated statements | Elevation of privilege | single-quoted literals with five-quote doubling, path wildcard escape, `-EncodedCommand` (Headline 11) |
| Deleting outside the install folder (uninstall, move, keep-saves) | Tampering | `gamelib-safety` known-install census and protected roots (82 D-10/D-16) |
| Syncing the wrong folder to the cloud (unresolved Documents) | Tampering | leave the location out, never guess (Pitfall 7) |
| Tokens on comet's argv visible to other local users via `ps` | Information disclosure | existing behaviour, parity; file a todo to evaluate `--from-heroic`-style file input if desired |
| Captured fixtures carrying account identifiers | Information disclosure | D-05 redaction + test |

## Sources

### Primary (HIGH confidence, read this session)
- `.planning/phases/92-gog-amazon-and-sideloaded-runners/92-CONTEXT.md`, `92-DISCUSSION-LOG.md`, `91-CONTEXT.md`, `90-RESEARCH.md` (pattern), `93-CONTEXT.md`, `94-CONTEXT.md`, `94-RESEARCH.md`, `82-STATE-OWNERSHIP.md`, `ROADMAP.md` (phases 90-93), `REQUIREMENTS-v0.11.md`
- `src/backend/storeManagers/gog/{games,library,user,constants,resumeProgress,windowsElevation,presence,redist,setup,stores}.ts`, `src/backend/save_sync.ts`, `src/backend/utils.ts` (binary lookup), `src/backend/utils/compatibility_layers.ts`, `src/backend/storeManagers/index.ts`, `src/backend/launchAdapters.ts`, `src/backend/safety/knownInstalls.ts`, `src/frontend/state/libraryState.ts`
- `src-tauri/crates/gamelib-launch/src/{hooks.rs, runner/mod.rs, runner/call_runner.rs, runner/redact.rs, runner/sanitize.rs}`, `gamelib-info/src/sysinfo/versions.rs`, `gamelib-store/src/host.rs`, `src-tauri/src/{native_router.rs, launch_dispatch.rs}`
- Schedule tests: `engineWineShimSchedule`, `humbleShortcutsShimSchedule`, `infoShimSchedule`, `launchPortComplete`, `storeMirrorSchedule`
- Quick `261128-tpe` PLAN/SUMMARY; completed todos for D-11/D-12a; pending todos for D-09/D-10
- Bundled binaries: `gogdl --version/--help` (1.3.0), `comet --version/--help` (0.2.0), run under a fake HOME
- Operator profile, read-only: `gog_store/installed.json`, `store_cache/gog_library.json` (D-09)

### Secondary (MEDIUM confidence)
- heroic-gogdl `main`: `gogdl/dl/progressbar.py`, `gogdl/saves.py`, `gogdl/cli.py`, `gogdl/launch.py` (github.com/Heroic-Games-Launcher/heroic-gogdl), may be newer than the bundled 1.3.0
- comet README (github.com/imLinguin/comet)

### Tertiary (LOW confidence, marked [ASSUMED])
- Web search for gogdl release history (no authoritative answer found; the local `--version` is the authority)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH: every primitive is in-repo and read; no new packages.
- Architecture: MEDIUM-HIGH: the seams mirror 90's approved shape; the cross-runner and probe rulings are open.
- Pitfalls: HIGH for codebase pitfalls; MEDIUM for gogdl behaviour until the D-05 captures.

**Research date:** 2026-12-03
**Valid until:** 2027-01-02 (30 days; re-check if 91 or 92.1 is planned first, because both change the schedule rows and shared seams)
