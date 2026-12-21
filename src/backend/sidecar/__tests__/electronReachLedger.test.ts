/**
 * Measured electron-reach ledger (Phase 34.2 Plan 11 — REQ-34.2-03, closing
 * verification gap #3 / code-review finding WR-02).
 *
 * `gameDetailsImportGate.test.ts`'s Gates 1/3/4 (and this slice's two module
 * docstrings, before this plan) asserted a property that does not hold: that
 * the game-details/settings/overrides slice reaches NO electron-importing
 * module TRANSITIVELY. Those gates are depth-1 regexes over each file's own
 * comment-stripped text — they can only see a file's own imports, never an
 * edge two hops away. `dispatch.ts` -> `../dialog/dialog` -> `electron` is a
 * real, two-hop edge those gates structurally cannot detect.
 *
 * **A non-empty reach set here is EXPECTED, not a defect.** `platform/index.ts`
 * installs a `Module._load` interception (the retired `installElectronHook`) that
 * rewrites every `require('electron')` inside the sidecar process to the
 * stub module BEFORE any backend module is imported — that is the real,
 * load-bearing mechanism that makes transitive electron reach safe at
 * runtime. This file does not (and must not try to) make that reach zero;
 * it measures it, commits the measurement, and fails loudly if it GROWS.
 *
 * **This is deliberately a growth-only (subset) tripwire, not a strict-
 * equality pin.** Phase 35 (the Electron cutover) is expected to shrink this
 * set over time as modules are decoupled from `electron` one at a time — a
 * strict-equality assertion would go red on every one of those legitimate
 * improvements. The committed `BASELINE_ELECTRON_REACHING_MODULES` array
 * below IS the Phase 35 cutover work-list: every path in it is a module that
 * genuinely still reaches `electron` (directly or transitively) from this
 * slice's four gated entry points, and is therefore hook-rescued rather than
 * genuinely electron-free.
 *
 * A resolver that silently stops traversing (a broken alias, a swallowed
 * exception, an over-eager `node_modules` filter) would make the growth
 * tripwire pass VACUOUSLY against an empty set — the same failure mode
 * WR-01/WR-04 record elsewhere in this slice. The anti-degradation test and
 * the graph-size test below exist specifically to rule that out.
 *
 * **UPDATE, plan 35-16 (post-wave gate fix, 2026-08-29): the reach set is now measured
 * zero, and that is the correct, expected end state, not a broken measurement.** Plan
 * 35-15 cleared every src/backend/ entry from BASELINE_ELECTRON_REACHING_MODULES (39 -> 2)
 * and left the remaining two (`src/common/types.ts`, `src/common/types/ipc.ts`) explicitly
 * marked as plan 35-16's. Plan 35-16 cleared both. The 'non-empty reach set is EXPECTED'
 * framing above described the porting era, when `electron` was still reachable and the
 * hook-rescue mechanism was load-bearing; it no longer holds, on purpose, now that the
 * Electron cutover (plan 35-14) has run and nothing under these four entry points imports
 * `electron` anymore. The BELOW-ZERO-ELSE-REGRESSION direction is now the tripwire: the
 * anti-degradation test asserts `measured.size === 0` and that none of the previously
 * load-bearing paths re-enter the set, INVERTED from its original non-empty/must-contain
 * shape, following the same invert-don't-delete rule 35-14 used for artifactTargets' D-11
 * guard and 35-15 used for this same test's SCOPE partition. Measured directly (not
 * transcribed) after the clearing commits: electronImportingFiles.size = 0,
 * visitedFiles.size = 256 (same run) -- confirming the empty reach set is a completed
 * traversal, not a vacuous one that visited nothing.
 *
 * **Phase 86 plan 18 (2026-11-23):** `discounts/fetchDiscounts.ts`, which the enrichment entry point
 * reached for the catalog request's `User-Agent`, is deleted: the fetch is Rust now. The resolver that
 * took its place (`info/discounts.ts`, itself deleted in Phase 92.1 plan 04 when `getGogDiscounts` went native)
 * imported `GOGUser` and the typed Rust transport, neither of which reached `electron`. Measured by running this test after the deletion: the reach set is still
 * empty, so no baseline entry moved and none was added; the anti-degradation test passes unchanged.
 */

import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import * as ts from 'typescript'
import { readFileSync } from 'fs'
import { dirname, join, relative, resolve } from 'path'

const REPO_ROOT = resolve(join(__dirname, '../../../..'))

const ENTRY_POINTS = [
  // 98.3-10 (2026-12-21): `gamedetails/dispatch.ts` and `sidecar/gameDetailsFlowRegistration.ts` were entry points here; both are deleted
  // (`kill`, the last game-details channel, is native).
  // Phase 98 Plan 10 (2026-12-18): gamedetails/overrides.ts was an entry point here; it is deleted -- `setGameMetadataOverride` is a native
  // `app-shell` send of the Rust router.
  // 98.1-10 (2026-12-19): enrichmentFlowRegistration.ts is deleted (the compatibility-mark channels are native); its entry line is gone.
  // Phase 98.2 Plan 24 / 98.2-24 (2026-12-20): shellFilesFlowRegistration.ts was an entry point here; it is deleted -- its
  // last channel, `resetHeroic`, is a native `app-shell` send of the Rust router.
  // Phase 98 Plan 01 (2026-12-18): clipboardFlowRegistration.ts was an entry point here; it is deleted -- the clipboard channels
  // are native `app-shell` channels of the Rust router.
  // Phase 84 Plan 06 (2026-11-21): loggerFlowRegistration.ts was an entry point here; it and
  // logger/uploader.ts (its electron edge) are deleted -- the uploaded-log channels are native.
  // Phase 34.4 Plan 08 (REQ-34.4-10, D-10): this slice's ported surface.
  // humbleFlowRegistration.ts is a brand-new registration module (plans
  // 34.4-04/05) that was never added as an entry point by those plans --
  // they explicitly deferred that edit to this plan. steamAuthFlowRegistration.ts
  // and settingsFlowRegistration.ts are EXTENDED by this slice (plans
  // 34.4-01/02/03) but, per the corrected reading recorded in this plan's
  // <interfaces> section, were NOT already entry points -- 34.4-RESEARCH.md's
  // claim that settingsFlowRegistration.ts was "already one of ENTRY_POINTS
  // (added in Phase 34.2)" does not hold against the actual seven-entry list
  // read at plan time. Adding all three is what makes the committed baseline
  // below a trustworthy Phase 35 cutover work-list rather than a partial one.
  // 94-29: humbleFlowRegistration.ts is deleted (every Humble channel is native); its entry line is gone.
  // 98.3-03 (2026-12-21): steamAuthFlowRegistration.ts is deleted (its last three channels are native); its entry line
  // is gone.
  // 98.1-17 (2026-12-19): settingsFlowRegistration.ts is deleted (every settings channel is native); its entry line is gone.
  // Phase 34.4.1 Plan 06 (REQ-34.4.1-06/09/11, D-08): this phase's two new
  // sidecar registration modules -- the embedded-browser login seam
  // (humbleLoginFlowRegistration.ts, plan 34.4.1-02) and the OAuth wiring
  // (oauthLoginFlowRegistration.ts, plan 34.4.1-09). This plan runs LAST
  // (wave 5), specifically so this regeneration sees the phase's COMPLETE
  // diff -- a ledger measured before the last code plan lands is a ledger
  // that has to be measured twice.
  // 94-29: humbleLoginFlowRegistration.ts is deleted likewise.
  // 98.4-10 (2026-12-21): `oauthLoginFlowRegistration.ts` and `loginSeamRegistration.ts` (the last two registration entries) are deleted
  // with the OAuth capture and the login seam. The walk is rooted at `handlers.ts` instead, the one module that registers everything the
  // sidecar still answers, so the ledger keeps walking the whole registration graph rather than an empty list.
  // Phase 34.5 Plan 13 (REQ-34.5-10, 34.3 D-10 / 34.4 D-10 standing obligation): this
  // slice's four registration modules. See SUMMARY for the full before/after measurement --
  // the plan-time prediction that `save_sync.ts` would enter the measured baseline via
  // `syncGOGSaves` did NOT hold: direct verification (deferred item 4, 34.5-12) shows
  // `syncGOGSaves`'s own handler chain never calls `getDefaultGogSavePaths`; the sole caller
  // of that function is the separate `getDefaultSavePath` channel, which is not one of this
  // slice's 38 and is not reachable from any of the four modules below. `save_sync.ts` is
  // imported ONLY by `main.ts` in this repo (grep-verified) -- an Electron-only file outside
  // this ledger's entry-point graph -- so it correctly does NOT appear in the measured set.
  //
  // UPDATE, Phase 34.6 Plan 10 (D-14): this stopped holding once `runnerMiscFlowRegistration.ts`
  // gained its own direct `getDefaultSavePath` import from `../save_sync` (a different edge than
  // the `syncGOGSaves` path this note ruled out). See `BASELINE_ELECTRON_REACHING_MODULES`'s
  // `save_sync.ts` entry below for the measured before/after.
  // Phase 92.3 Plan 15: `runnerAuthFlowRegistration.ts` is deleted (its last channels are native), so it is no longer an entry point.
  // Phase 94 Plan 22: `shortcutsFlowRegistration.ts` is deleted (its channels are scheduled resolvers answered by
  // Rust, and the hotkey channel moved to `appShellFlowRegistration.ts`, already an entry point), so it is no
  // longer an entry point (the walk throws on an entry it cannot read).
  // Phase 98.1 Plan 11: `runnerMiscFlowRegistration.ts` is deleted (its channels are native), so it is no longer an entry point.
  // Phase 34.6 Plan 05 (REQ-34.6-04/07/13, 2026-08-23): this plan's
  // frontendReady/changeTrayColor registration module. Never previously an
  // entry point. See the BASELINE_ELECTRON_REACHING_MODULES header comment
  // below for the measured before/after.
  // 98.4-09 (2026-12-21): `appShellFlowRegistration.ts` is deleted (its channels are native), so it is no longer an entry point.
  // 98.2-22 (2026-12-20): `installFlowRegistration.ts` is deleted (its last channel, `checkGameUpdates`, is native), so
  // it is no longer an entry point. The header comments below that name it are its history.
  // Phase 91.1 Plan 22 (D-22): the EOS overlay registration module (a 34.6-08 entry point) is deleted, the eight channels being native
  // `legendary` channels. `eos_overlay.ts` stays in the walk through the other entry points (it was already in the baseline below).
  // Phase 94 Plan 04 (D-03): the login-window seam install moved out of humbleLoginFlowRegistration.ts
  // into its own registration module (a new registration module joins the walk, the 34.x convention).
  // It outlives humbleLoginFlowRegistration.ts, which 94-29 deletes, so the seam install and the
  // browser user agent it reads stay walked. Its imports (login/userAgent.ts, login/loginWindowSeam.ts)
  // were already in the visited set through the Humble and OAuth registrations; the measured electron
  // reach set stays unchanged.
  join(REPO_ROOT, 'src/backend/sidecar/handlers.ts')
]

// Regenerated at plan-execution time (2026-07-26, Phase 34.3 Plan 07), not
// pasted from planning-time prose. Sorted, repo-relative.
//
// IN-04(a) (gap cycle 1, closed 2026-08-23): this note used to cite an
// "(accepted, explained) 192-vs-194 total-file-count discrepancy" with no date
// attached, which read as a live figure. It never was one -- both numbers were
// one-off 2026-07-26 readings of `visitedFiles.size`, and the walk had already
// moved off BOTH of them (to 193) by the time the review that raised this
// finding ran. Every count in this header now carries the date and phase that
// measured it; none of them is current by construction. Latest reading:
// `visitedFiles.size` 239 / `electronImportingFiles.size` 35, measured
// 2026-08-23. The property this file enforces has never been a total-file
// count -- it is that the electron-importing SET does not grow, which is why
// the size-drift the old note described was accepted rather than chased.
//
// Phase 34.3 Plan 07 (REQ-34.3-10, D-10) extended ENTRY_POINTS with this
// slice's three registration modules and re-ran computeElectronReach() (via a
// temporary one-off measurement print statement, removed after capture -- see
// 34.3-07-SUMMARY.md for the exact before/after measurement). The ONLY new
// module the measured set gained is src/backend/logger/uploader.ts below --
// exactly the edge D-10's own purpose section names (logger/uploader.ts:1
// imports `app` from 'electron', reached transitively via
// loggerFlowRegistration.ts). No other path appeared or disappeared; the
// prior 34.2 baseline's 29 entries are unchanged.
//
// Phase 34.4 Plan 08 (REQ-34.4-10/15, D-10) extended ENTRY_POINTS with
// humbleFlowRegistration.ts, steamAuthFlowRegistration.ts and
// settingsFlowRegistration.ts and re-ran computeElectronReach() via the same
// temporary-print-statement procedure (before: 30 electron-importing
// modules / visitedFiles.size 202; after: 34 modules / visitedFiles.size
// 217). The Steam and settings additions contributed ZERO new electron
// reach, as predicted (the four Steam modules and settingsFlowRegistration's
// libraryManagerMap import zero electron). The Humble half gained FOUR new
// modules, not the three this plan's own <interfaces> section (and
// RESEARCH.md) predicted -- the measurement disagreed with the prediction,
// and per the plan's explicit rule the measurement wins:
//   - src/backend/humble/user.ts        (predicted)
//   - src/backend/humble/adapter.ts     (predicted)
//   - src/backend/humble/expirationAlerts.ts (predicted, two-hop)
//   - src/backend/humble/userAgent.ts   (moved to src/backend/login/ by 94-04; NOT predicted by the plan or
//     RESEARCH.md -- imports `app` from 'electron' at userAgent.ts:1, and is
//     reached two-hop via humbleFlowRegistration.ts -> humble/user.ts:16
//     (`import { standardBrowserUserAgent } from './userAgent'`), and again
//     via humbleFlowRegistration.ts -> humble/library.ts:12 -> ./adapter ->
//     adapter.ts:13's identical import. Neither RESEARCH.md's canonical_refs
//     nor 34.4-CONTEXT.md's D-10 section named this module -- both
//     enumerated only the two DIRECT electron imports in user.ts/adapter.ts
//     and the one transitive edge through library.ts, missing this second,
//     independently-electron-importing transitive dependency of both.
// See 34.4-08-SUMMARY.md for the full before/after captured output.
//
// Phase 34.4.1 Plan 06 (REQ-34.4.1-06/09/11, D-08) extended ENTRY_POINTS with
// humbleLoginFlowRegistration.ts (plan 34.4.1-02, the embedded-browser login
// seam) and oauthLoginFlowRegistration.ts (plan 34.4.1-09, the OAuth wiring)
// and re-ran computeElectronReach() via the same temporary-print-statement
// procedure (before: 34 electron-importing modules / visitedFiles.size 219;
// after: 34 modules / visitedFiles.size 222). The measurement AGREED with the
// prediction this plan's own <context> section made: neither registration
// module, nor anything they transitively pull in (loginWindowSeam.ts,
// oauthLoginCapture.ts, common/types/oauthLogin.ts, humble/user.ts,
// humble/adapter.ts), imports 'electron' directly -- humble/user.ts and
// humble/adapter.ts were already baselined by 34.4 Plan 08 above, and the
// three OAuth-runner modules (frontend/screens/WebView/useTauriOAuthLogin.ts
// and friends) are outside the sidecar's own entry-point graph. The set of
// electron-importing modules is therefore UNCHANGED at 34; only
// visitedFiles.size grew (+3), reflecting the three new first-party files now
// walked. See 34.4.1-06-SUMMARY.md for the full before/after captured output.
//
// Phase 34.5 Plan 13 (REQ-34.5-10, D-10 standing obligation) extended
// ENTRY_POINTS with this slice's four registration modules
// (runnerAuthFlowRegistration.ts, wineToolsFlowRegistration.ts,
// shortcutsFlowRegistration.ts, runnerMiscFlowRegistration.ts) and re-ran
// computeElectronReach() via the same temporary-print-statement procedure
// (before: 34 electron-importing modules / visitedFiles.size 222; after: 34
// modules / visitedFiles.size 226). The measured set of electron-importing
// modules is UNCHANGED at 34 -- only visitedFiles.size grew (+4, exactly the
// four new entry-point files themselves; everything they transitively pull
// in -- storeManagers/legendary/user.ts, storeManagers/gog/user.ts,
// shortcuts/shortcuts/shortcuts.ts, shortcuts/nonesteamgame/nonesteamgame.ts,
// tools/index.ts, wine/manager/utils.ts, etc. -- was already walked via prior
// slices' entry points, most load-bearingly storeManagers/index.ts's own
// eager cross-runner construction reached via steamAuthFlowRegistration.ts's
// load-bearing first import).
//
// THE MEASUREMENT DISAGREED WITH THIS PLAN'S OWN PREDICTION, and per the
// plan's explicit rule the measurement wins: <interfaces> predicted
// `save_sync.ts` would be a CONFIRMED NEW entry (direct `import { app } from
// 'electron'` at save_sync.ts:12). It did not appear. Direct verification
// (this plan's own re-check of deferred item 4 from 34.5-12,
// `deferred-items.md`) shows `save_sync.ts` is imported from exactly one
// first-party file in this repo: `src/backend/main.ts` (grep-verified,
// `grep -rln save_sync src/`) -- an Electron-only file that is not, and has
// never been, one of this ledger's entry points. `syncGOGSaves`'s own
// handler chain (`libraryManagerMap['gog'].getGame(appName).syncSaves(arg,
// '', gogSaves)`, in runnerMiscFlowRegistration.ts) never calls
// `getDefaultGogSavePaths`; the sole caller of that function is the separate
// `getDefaultSavePath` channel (save_sync.ts:17-27), which is not one of this
// slice's 38 channels and remains genuinely unported. CONTEXT.md's D-09 and
// 34.5-RESEARCH.md's Pitfall 1 both asserted the `syncGOGSaves` reach claim;
// both are wrong on this specific point and the correction is recorded here
// rather than absorbed silently -- this is a planning-time gap, not a defect
// in this measurement. See 34.5-13-SUMMARY.md for the full before/after
// captured output and the corrected claim.
// Phase 34.4.1 Plan 12 (REQ-34.4.1-02/REQ-34.4.1-GAP-02, gap-cycle closure for
// F-1/S-10, 34.3 D-10 standing rule) extended the measured set by exactly one
// module: src/backend/humble/secretStore.ts. This plan moved the
// encryptionAvailable/encryptCookie/decryptCookie bodies (which used to live
// inline in humble/user.ts:1's `import { safeStorage, session } from
// 'electron'`) into a new dedicated module, secretStore.ts, which now carries
// its OWN direct `import { safeStorage } from 'electron'`. humble/user.ts is
// unchanged in the baseline (it still imports `session` from 'electron'
// directly at its own line 1) -- this is a NEW edge, not a moved one, since
// user.ts's electron-importing status does not depend on secretStore.ts's.
// Re-ran computeElectronReach() via the standing temporary-print-statement
// procedure at execution time (before: 34 electron-importing modules; after:
// 35 modules -- the ONE new addition below). No other module entered or left
// the set.
//
// Phase 34.5 gap cycle 6 Plan 43 (REQ-34.5-10, 34.3 D-10 / 34.4 D-10
// standing obligation): getInstallInfo (F-34.5-G6-10) was moved verbatim
// into gamedetails/dispatch.ts (already ENTRY_POINTS[0]) and registered in
// gameDetailsFlowRegistration.ts (already ENTRY_POINTS[2]) -- neither file
// gained a new import statement to a module outside the existing 'common/
// types' edge both already had. The planning-time prediction was that both
// readings would be IDENTICAL; per the plan's own rule that prediction is
// not evidence and was not transcribed -- computeElectronReach() was run
// TWICE via a temporary one-off measurement script (removed after capture):
// once with dispatch.ts/gameDetailsFlowRegistration.ts's content swapped
// for their pre-Task-1 (HEAD~1) versions (via `git show`, working tree
// untouched) and once against the current post-Task-1 disk state.
//   BEFORE (pre-Task-1): electronImportingFiles.size 35, visitedFiles.size 228
//   AFTER  (post-Task-1): electronImportingFiles.size 35, visitedFiles.size 228
// MEASURED, UNCHANGED -- the two electronImportingFiles sets are set-equal
// (verified by sorted-array deep-equality, not just size comparison) and
// visitedFiles.size delta is exactly 0. The prediction happened to hold this
// time, but only the measurement -- not the prediction -- is recorded as the
// baseline's justification. No new entry below; the `> 224` floor in the
// 'reachability sanity' test is unchanged (228 is still comfortably above
// it) and is not raised, per that test's own never-lower/only-raise-when-
// no-longer-meaningful instruction.
//
// Phase 34.6 Plan 05 (REQ-34.6-04/07/13, 2026-08-23) extended ENTRY_POINTS
// with appShellFlowRegistration.ts (this plan's frontendReady/changeTrayColor
// registration module; never previously an entry point) and re-ran
// computeElectronReach() via the standing temporary-print-statement
// procedure -- MEASURED both directions, not predicted:
//   BEFORE (without appShellFlowRegistration.ts): electronImportingFiles.size
//     35, visitedFiles.size 239
//   AFTER  (with appShellFlowRegistration.ts):     electronImportingFiles.size
//     35, visitedFiles.size 244
// MEASURED, UNCHANGED -- the two electronImportingFiles sets are set-equal
// (identical sorted 35-entry arrays, not just size comparison). No new module
// entered the electron-reaching set: appShellFlowRegistration.ts's own new
// imports (appshell/themes.ts, appshell/releases.ts, appshell/language.ts,
// dialog/dialog.ts, utils.ts, utils/aborthandler/aborthandler.ts, config.ts,
// constants/key_value_stores.ts, logger/index.ts,
// common/types/sidecarTransport.ts, sendChannelObservable.ts, sidecarRpc.ts,
// platform/index.ts) were either already electron-free or already visited via
// other entry points in this same file's graph (`dialog/dialog.ts` was
// already baselined above, reached via gamedetails/dispatch.ts). No new entry
// below. visitedFiles.size grew by +5 (239 -> 244), reflecting exactly the
// five newly-visited first-party files this module alone pulls in that no
// prior entry point reached: appShellFlowRegistration.ts itself,
// appshell/themes.ts, appshell/releases.ts, appshell/language.ts, and
// sendChannelObservable.ts. The `> 224` floor in the 'reachability sanity'
// test is unchanged (244 is even more comfortably above it than the prior
// 228 reading was) and is not raised, per that test's own
// never-lower/only-raise-when-no-longer-meaningful instruction.
//
// Phase 34.6 Plan 06 (REQ-34.6-04/13, 2026-08-24) extended ENTRY_POINTS with
// installFlowRegistration.ts (this plan's moveInstall/importGame port; never
// previously an entry point) and re-ran computeElectronReach() via the
// standing temporary-print-statement procedure -- MEASURED both directions,
// not predicted:
//   BEFORE (without installFlowRegistration.ts): electronImportingFiles.size
//     35, visitedFiles.size 244
//   AFTER  (with installFlowRegistration.ts):     electronImportingFiles.size
//     35, visitedFiles.size 246
// MEASURED, UNCHANGED -- the two electronImportingFiles sets are set-equal
// (identical sorted 35-entry arrays, not just size comparison). No new module
// entered the electron-reaching set: getGame/isEpicServiceOffline/
// sendGameStatusUpdate/writeConfig (backend/utils.ts, already baselined),
// notify/showDialogBoxModalAuto (dialog/dialog.ts, already baselined),
// logError/logInfo/LogPrefix (backend/logger, electron-free), and i18next
// (external library, not first-party) were all either already
// electron-reaching via existing entry points or genuinely electron-free.
// No new entry below. visitedFiles.size grew by +2 (244 -> 246) -- diffed the
// two full visitedFiles sets (not just the size delta): the two newly-visited
// first-party files are installFlowRegistration.ts itself (the new entry
// point) and src/backend/utils/checkGameUpdates.ts (imported at
// installFlowRegistration.ts's `checkGameUpdates` handler; not previously
// reached by any of this file's other entry points, and itself electron-free
// -- it does not appear in electronImportingFiles). The `> 224` floor in the
// 'reachability sanity' test is unchanged (246 is even more comfortably above
// it than the prior 244 reading was) and is not raised, per that test's own
// never-lower/only-raise-when-no-longer-meaningful instruction.
//
// Phase 34.6 Plan 08 (REQ-34.6-13, 2026-08-24) extended ENTRY_POINTS with
// eosOverlayFlowRegistration.ts (this plan's 8-channel EOS overlay port;
// never previously an entry point) and re-ran computeElectronReach() via the
// standing temporary-print-statement procedure -- MEASURED both directions,
// not predicted:
//   BEFORE (without eosOverlayFlowRegistration.ts): electronImportingFiles.size
//     35, visitedFiles.size 246
//   AFTER  (with eosOverlayFlowRegistration.ts):     electronImportingFiles.size
//     35, visitedFiles.size 247
// MEASURED, UNCHANGED -- the two electronImportingFiles sets are set-equal
// (identical sorted 35-entry arrays, not just size comparison). No new module
// entered the electron-reaching set: `eos_overlay.ts` (the module this entry
// point's own docstring names as the new `dialog` edge) was ALREADY in the
// baseline below -- it is transitively reached via
// runnerAuthFlowRegistration.ts -> storeManagers/legendary/user.ts ->
// storeManagers/index.ts's eager cross-runner construction, which was already
// walked by Phase 34.5 Plan 13's own entry-point additions. No new entry
// below. visitedFiles.size grew by +1 (246 -> 247), exactly the one
// newly-visited first-party file this entry point alone contributes:
// eosOverlayFlowRegistration.ts itself (every module it imports --
// platform/index.ts and eos_overlay.ts -- was already visited via other entry
// points in this same file's graph). The `> 224` floor in the 'reachability
// sanity' test is unchanged (247 is even more comfortably above it than the
// prior 246 reading was) and is not raised, per that test's own
// never-lower/only-raise-when-no-longer-meaningful instruction.
const BASELINE_ELECTRON_REACHING_MODULES: string[] = [
  // TWO ENTRIES, and both are OUT OF PLAN 35-15's SCOPE by design.
  //
  // This array held 39 entries at plan time; its header calls it the Phase 35 cutover
  // work-list. Plan 35-15 rewrote every `from 'electron'` under src/backend/, so every
  // BACKEND entry is cleared and its reach-chain comment deleted with it. What remains is
  // reached THROUGH the backend but does not live in it:
  'src/common/types.ts', // 35-16 owns this: a Form 2 electron type-import under src/common/
  'src/common/types/ipc.ts' // 35-16: same, and the file D-35-13-02 flags as non-mechanical
  //
  // FOR PLAN 35-18's D-03 GREP GATE: the length is 2, NOT 0. D-03's success test therefore
  // carries a documented asterisk rather than being a clean single grep, and 35-18 must
  // expect these two until 35-16 clears them. Recorded here because 35-18 reads this number.
]

interface ElectronReachResult {
  /** Absolute, resolved paths of every first-party .ts file reached from the entry points. */
  visitedFiles: Set<string>
  /** Repo-relative paths of files that themselves directly `import ... from 'electron'`. */
  electronImportingFiles: Set<string>
}

function loadCompilerOptions(): ts.CompilerOptions {
  const configPath = ts.findConfigFile(
    REPO_ROOT,
    ts.sys.fileExists,
    'tsconfig.json'
  )
  if (!configPath) {
    throw new Error(
      `electronReachLedger: could not find tsconfig.json starting from ${REPO_ROOT}`
    )
  }
  const configFile = ts.readConfigFile(configPath, ts.sys.readFile)
  if (configFile.error) {
    throw new Error(
      `electronReachLedger: failed to read ${configPath}: ${ts.flattenDiagnosticMessageText(configFile.error.messageText, '\n')}`
    )
  }
  const parsed = ts.parseJsonConfigFileContent(
    configFile.config,
    ts.sys,
    dirname(configPath)
  )
  return parsed.options
}

/**
 * Collects every module specifier a source file references via
 * `import ... from '...'`, `export ... from '...'`, dynamic `import('...')`,
 * or `require('...')` -- regardless of whether the import is type-only,
 * since a `import type { X } from 'electron'` (e.g. `common/types/ipc.ts`)
 * still marks the importing file as electron-reaching for this ledger's
 * purpose: it is still a real source-level dependency edge, and the whole
 * point of this file is to see edges the depth-1 gates cannot.
 */
function collectModuleSpecifiers(sourceFile: ts.SourceFile): string[] {
  const specifiers: string[] = []

  function visit(node: ts.Node): void {
    if (
      (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) &&
      node.moduleSpecifier &&
      ts.isStringLiteral(node.moduleSpecifier)
    ) {
      specifiers.push(node.moduleSpecifier.text)
    } else if (
      ts.isCallExpression(node) &&
      node.expression.kind === ts.SyntaxKind.ImportKeyword &&
      node.arguments.length > 0 &&
      node.arguments[0] !== undefined &&
      ts.isStringLiteral(node.arguments[0])
    ) {
      // Dynamic `import('...')` -- TS parses the callee as a bare
      // ImportKeyword token rather than an Identifier, so this cannot use
      // `ts.isIdentifier` like the `require(...)` branch below.
      specifiers.push(node.arguments[0].text)
    } else if (
      ts.isCallExpression(node) &&
      ts.isIdentifier(node.expression) &&
      node.expression.text === 'require' &&
      node.arguments.length > 0 &&
      node.arguments[0] !== undefined &&
      ts.isStringLiteral(node.arguments[0])
    ) {
      specifiers.push(node.arguments[0].text)
    }
    ts.forEachChild(node, visit)
  }

  visit(sourceFile)
  return specifiers
}

function toRepoRelative(absolutePath: string): string {
  return relative(REPO_ROOT, absolutePath).split('\\').join('/')
}

/**
 * BFS over the real transitive import graph starting at `entryPoints`,
 * resolved via `ts.resolveModuleName` against the repo's own `tsconfig.json`
 * (so `backend/*` / `common/*` baseUrl-relative specifiers resolve exactly
 * as `tsc` and this repo's own `jest.config.js` (`modulePaths:
 * [compilerOptions.baseUrl]`) resolve them). The bare specifier `'electron'`
 * is a TERMINAL marker: it is never itself resolved or walked, only recorded
 * against the file that imported it. External-library and `node_modules`
 * results are never followed -- this ledger is a first-party-only graph.
 * Visited files are memoised so the walk terminates on the graph's cycles.
 */
function computeElectronReach(
  entryPoints: string[],
  options: ts.CompilerOptions
): ElectronReachResult {
  const visited = new Set<string>()
  const electronImportingFiles = new Set<string>()
  const queue: string[] = entryPoints.map((entry) => resolve(entry))

  // IN-02 (Phase 34.2 gap cycle 1): this was `while (queue.length > 0)` with a
  // `const current = queue.shift(); if (current === undefined) break` inside --
  // a branch that could never be taken, because the loop condition already
  // guaranteed a non-empty queue. Unreachable code inside a file whose stated
  // purpose is proving this walk does not silently short-circuit.
  //
  // Rewritten so the undefined check IS the loop condition: the same guarantee,
  // with no dead branch and no non-null assertion.
  for (
    let current = queue.shift();
    current !== undefined;
    current = queue.shift()
  ) {
    if (visited.has(current)) continue
    visited.add(current)

    let content: string
    try {
      content = readFileSync(current, 'utf-8')
    } catch (error) {
      throw new Error(
        `electronReachLedger: could not read ${current} while walking the import graph from its importer(s): ${
          error instanceof Error ? error.message : String(error)
        }`
      )
    }

    const sourceFile = ts.createSourceFile(
      current,
      content,
      ts.ScriptTarget.ES2017,
      true
    )

    for (const specifier of collectModuleSpecifiers(sourceFile)) {
      if (specifier === 'electron') {
        electronImportingFiles.add(toRepoRelative(current))
        continue
      }

      const { resolvedModule } = ts.resolveModuleName(
        specifier,
        current,
        options,
        ts.sys
      )
      if (!resolvedModule) continue
      if (resolvedModule.isExternalLibraryImport) continue

      const resolvedPath = resolvedModule.resolvedFileName
      if (resolvedPath.includes('node_modules')) continue
      if (resolvedPath.endsWith('.d.ts')) continue
      if (!/\.(ts|tsx)$/.test(resolvedPath)) continue

      const normalized = resolve(resolvedPath)
      if (!visited.has(normalized)) {
        queue.push(normalized)
      }
    }
  }

  return { visitedFiles: visited, electronImportingFiles }
}

/** Floor on files the reach walk visits (D-05), originally `> 224`. Lowered only when files are really deleted, with a dated line. */
// 225 -> 224 at Phase 98.2 plan 98.2-23 (2026-12-20): the TS Clear Cache, its cache shims, `info/wiki.ts`, the nile stores mirror and their
// tests are deleted. Measured 224.
// 224 -> 221 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted, with what only it reached; measured 221.
// 98.3-03 (2026-12-21): 221 -> 213, steamAuthFlowRegistration.ts is deleted, with what only it reached; measured 213.
// 98.3-08 (2026-12-21): 213 -> 211, `dispatch.repair` and the maintenance driver are deleted (Verify is native); measured 211.
// 211 -> 203 at 98.3-10 (2026-12-21), the two game-details entry points are deleted; measured 203.
// 98.3-12 (2026-12-21): 203 -> 199, the TS 32-bit recovery is deleted with its tests; measured 199.
// 98.3-13 (2026-12-21): 199 -> 171, the TS bridge install route is deleted, with what only it reached; measured 171.
// 98.3-14 (2026-12-21): 171 -> 166, the session shim's lease side and the sign-in listeners are deleted, with what only they reached; measured 166.
// 98.4-06 (2026-12-21): 166 -> 165, `quitHandler.ts`, `bridgeShims.ts` and `bridgeReplies.ts` are deleted (the quit is Rust's); measured 165.
const VISITED_FILES_FLOOR = 74 // 135 -> 74 (98.4-09, 2026-12-21: `appShellFlowRegistration.ts`, an entry point whose imports (utils.ts, config.ts and what they reach) made up most of the walk, is deleted; measured 74). Earlier:  165 -> 135 (98.4-08, 2026-12-21: protocol.ts, the TS store routers, the Steam router and launch shims, the save and library shims and the schedules they fed are deleted; measured 135)

describe('electronReachLedger (Phase 34.2 Plan 11 — REQ-34.2-03, gap #3 / WR-02)', () => {
  let reachResult: ElectronReachResult

  beforeAll(() => {
    const options = loadCompilerOptions()
    reachResult = computeElectronReach(ENTRY_POINTS, options)
  }, 30000)

  it('growth tripwire: every electron-importing module measured today is present in the committed baseline', () => {
    const measured = [...reachResult.electronImportingFiles].sort()
    const newModules = measured.filter(
      (mod) => !BASELINE_ELECTRON_REACHING_MODULES.includes(mod)
    )
    if (newModules.length > 0) {
      throw new Error(
        `A NEW electron-importing module has entered the sidecar's reach graph and is ` +
          `NOT in the committed baseline: ${newModules.join(', ')}. This is not ` +
          `automatically a bug -- platform/index.ts's Module._load hook safely rescues ` +
          `transitive electron reach at runtime -- but the baseline must be updated ` +
          `deliberately, after review, never silently. If this addition was reviewed and ` +
          `accepted, add the new path(s) to BASELINE_ELECTRON_REACHING_MODULES above with ` +
          `a comment explaining why.`
      )
    }
    expect(newModules).toEqual([])
  }, 30000)

  it('anti-degradation: the measured set is empty (post-cutover) and no former load-bearing electron-reaching edge remains reachable', () => {
    const measured = reachResult.electronImportingFiles
    // INVERTED by plan 35-16 (post-wave gate fix). This assertion required the measured
    // set to be non-empty -- an anti-vacuity guard for the porting era, when an empty set
    // meant a broken traversal rather than a completed cutover. Plan 35-16 cleared the last
    // two entries the baseline still carried (`src/common/types.ts`, `src/common/types/ipc.ts`),
    // so an empty set is now the correct, measured answer -- confirmed by re-running this
    // exact walk after the clearing commits and instrumenting it directly (not transcribed
    // from either test's own assertions): electronImportingFiles.size = 0 and, in the SAME
    // run, `reachability sanity`'s visitedFiles.size = 256 (comfortably above the 224 floor
    // below), ruling out a vacuous traversal (one that visits nothing) as the reason reach
    // measured zero.
    expect(measured.size).toBe(0)

    const requiredModules = [
      'src/backend/dialog/dialog.ts',
      'src/backend/ipc.ts',
      // 88.3-17: `src/backend/launcher.ts` (the TS funnel) is deleted; its edge is the boot launcher's module, which
      // `storeManagers/index.ts` imports the same way.
      'src/backend/launchrust/launcher.ts',
      // `src/backend/storeSearch/itad.ts` left this list in Phase 86 Plan 17: the TS store search is deleted.
      'src/backend/process/appPaths.ts',
      'src/backend/utils.ts',
      'src/common/types.ts',
      // Phase 34.3 Plan 07 (D-10) required 'src/backend/logger/uploader.ts' here (reached via
      // loggerFlowRegistration.ts). Phase 84 Plan 06 (2026-11-21) deleted both files, so the edge
      // is gone from the tree and from this list.
      // Phase 34.4 Plan 08 (D-10): the four new Humble edges, each
      // anti-vacuity-protected so a future refactor that quietly drops one
      // fails this test instead of silently shrinking the measured set.
      // Phase 94 Plan 30: the three `src/backend/humble/` edges (user.ts, adapter.ts, expirationAlerts.ts) died with the
      // directory (the Humble services are Rust's); the visited-files floor below is untouched (about 522 visited files).
      // 98.4-10 (2026-12-21): `src/backend/login/userAgent.ts` left this list with the file: a deleted module is absent from the measured
      // set trivially, so keeping it would be a tripwire that cannot fire.
      // Phase 34.4.1 Plan 06 (D-08): no new edge was added here -- the
      // measurement confirmed humbleLoginFlowRegistration.ts and
      // oauthLoginFlowRegistration.ts contribute ZERO new electron-importing
      // modules (see the BASELINE_ELECTRON_REACHING_MODULES header comment
      // above for the full before/after).
      //
      // Phase 34.5 Plan 13 (REQ-34.5-10, D-10): the measurement found ZERO
      // brand-new electron-importing modules (this phase's own prediction of
      // a new `save_sync.ts` entry did NOT hold -- see the header comment
      // above for the correction), so there is no new SET member to
      // anti-vacuity-protect here. What this plan DOES add is independent
      // anchoring: these four already-baselined paths are now reached
      // DIRECTLY by this slice's own entry points (previously only reached
      // transitively via steamAuthFlowRegistration.ts's load-bearing
      // storeManagers/index.ts import and humbleFlowRegistration.ts), so a
      // future refactor that broke ONLY those Steam/Humble edges would no
      // longer silently stop covering these paths -- this phase's own
      // modules independently require them.
      // Phase 94 Plan 22: the two `src/backend/shortcuts/...` lines anchored to `shortcutsFlowRegistration.ts` died
      // with it. Nothing in the entry-point graph imports the TypeScript shortcut modules any more (the store
      // managers import `humbleshortcuts/shortcuts.ts`, which reaches no electron module); 94-24 deleted them.
      // 92.1-18: `storeManagers/gog/user.ts` left this list with the file (92.1-16): a deleted module is absent from the
      // measured set trivially, so keeping it would be a tripwire that cannot fire.
      'src/backend/storeManagers/legendary/user.ts' // direct: runnerAuthFlowRegistration.ts
    ]
    // INVERTED by plan 35-15. This assertion required each known load-bearing module to still
    // REACH electron -- an anti-degradation tripwire for the porting era, when a module dropping
    // out of the set meant a broken measurement rather than progress. The cutover is the event
    // that makes the premise false on purpose: reach is now zero BY DESIGN.
    //
    // Inverted rather than deleted, for the same reason 35-14 inverted artifactTargets' D-11
    // guard: deleting it drops the tripwire entirely, while inverting keeps one pointing the
    // other way. If any of these modules starts reaching electron again, something has undone
    // the cutover and that needs to be deliberate.
    //
    // Plan 35-15 partitioned this loop by SCOPE (`src/common/` exempted, "still owed to
    // plan 35-16") because it owned src/backend/ only and `src/common/types.ts` legitimately
    // still reached electron at that point. Plan 35-16 cleared BOTH remaining baseline entries
    // (`src/common/types.ts` and `src/common/types/ipc.ts`, confirmed by grep: neither imports
    // `electron` after commits e975bb456/5dfd07e07) -- nothing is still owed, so the `src/common/`
    // exemption is removed here and every required module below is now expected to be ABSENT
    // from the measured set, with no exceptions. A future module re-adding an electron import at
    // any of these paths (backend or common) fails this test instead of silently regressing.
    for (const requiredModule of requiredModules) {
      expect(measured.has(requiredModule)).toBe(false)
    }
  }, 30000)

  it('reachability sanity: the walk actually traverses the graph rather than stopping at depth 1', () => {
    // Phase 34.3 Plan 07 (D-10): three new entry points grew visitedFiles.size
    // to a measured 202. Raised the floor from 100 to 150 -- comfortably below
    // the measured size, so the guard stays meaningful (never lowered, per the
    // plan's explicit instruction).
    //
    // Phase 34.4 Plan 08 (D-10): three more new entry points grew
    // visitedFiles.size further, to a measured 217. Raised the floor from
    // 150 to 200 -- comfortably below the measured size, never lowered, per
    // the same instruction.
    //
    // Phase 34.4.1 Plan 06 (D-08): two more new entry points
    // (humbleLoginFlowRegistration.ts, oauthLoginFlowRegistration.ts) grew
    // visitedFiles.size further, to a measured 222. Raised the floor from
    // 200 to 220 -- comfortably below the measured size, never lowered, per
    // the same instruction.
    //
    // Phase 34.5 Plan 13 (REQ-34.5-10, D-10): four more new entry points
    // (runnerAuthFlowRegistration.ts, wineToolsFlowRegistration.ts,
    // shortcutsFlowRegistration.ts, runnerMiscFlowRegistration.ts) grew
    // visitedFiles.size further, to a measured 226. Raised the floor from
    // 220 to 224 -- comfortably below the measured size, never lowered, per
    // the same instruction.
    //
    // Phase 34.5 gap cycle 6 Plan 43 (REQ-34.5-10): no new entry point was
    // added -- this plan only ported getInstallInfo into two files already
    // in ENTRY_POINTS. Measured BEFORE/AFTER (see the BASELINE_ELECTRON_
    // REACHING_MODULES header comment above for the full two-run
    // measurement): visitedFiles.size 228 both times -- UNCHANGED, and
    // measured, not transcribed. 228 is comfortably above the existing 224
    // floor, so the floor is NOT raised, per this test's own
    // never-lower/only-raise-when-no-longer-meaningful instruction.
    //
    // Phase 34.6 Plan 06 (REQ-34.6-04/13): installFlowRegistration.ts added
    // as a new entry point grew visitedFiles.size further, to a measured 246
    // (see the BASELINE_ELECTRON_REACHING_MODULES header comment above for
    // the full BEFORE/AFTER measurement). 246 is comfortably above the
    // existing 224 floor, so the floor is NOT raised, per this test's own
    // never-lower/only-raise-when-no-longer-meaningful instruction.
    //
    // Phase 34.6 Plan 08 (REQ-34.6-13): eosOverlayFlowRegistration.ts added
    // as a new entry point grew visitedFiles.size further, to a measured 247
    // (see the BASELINE_ELECTRON_REACHING_MODULES header comment above for
    // the full BEFORE/AFTER measurement). 247 is comfortably above the
    // existing 224 floor, so the floor is NOT raised, per this test's own
    // never-lower/only-raise-when-no-longer-meaningful instruction.
    assertAtOrAboveFloor(
      'electronReachLedger visited files',
      reachResult.visitedFiles.size,
      VISITED_FILES_FLOOR
    )
    // 224 -> 223 with the floor above (98.2-23).
    // 223 -> 220 at 98.2-24 (2026-12-20): `shellFilesFlowRegistration.ts` is deleted, with what only it reached; measured 220.
    // 220 -> 212 at 98.3-03 (2026-12-21), with the floor above.
    // 212 -> 210 at 98.3-08, with the floor above.
    // 210 -> 202 at 98.3-10 (2026-12-21): `dispatch.ts` and `gameDetailsFlowRegistration.ts` are deleted, with what only they
    // reached; measured 203.
    // 98.3-12 (2026-12-21): 202 -> 198, the TS 32-bit recovery is deleted; measured 199.
    // 98.3-13 (2026-12-21): 198 -> 170, with the floor above; measured 171.
    // 98.3-14 (2026-12-21): 170 -> 165, with the floor above; measured 166.
    // 98.4-06 (2026-12-21): 165 -> 164, with the floor above; measured 165.
    // 98.4-08 (2026-12-21): 164 -> 160, with the floor above (`protocol.ts` is deleted); 160 -> 134, the TS store routers and their tail
    // are deleted; measured 135.
    // 98.4-09 (2026-12-21): 134 -> 73, with the floor above (`appShellFlowRegistration.ts` is deleted); measured 74.
    expect(reachResult.visitedFiles.size).toBeGreaterThan(73)
  }, 30000)

  // 98.3-10 (2026-12-21): the gap-#3 case (`gamedetails/dispatch.ts` reaching `dialog.ts`, which imported electron) went with
  // `dispatch.ts`. `dialog.ts` stays in the anti-degradation list above, so a returning electron import still fails.

  describe('cannot pass vacuously (D-05)', () => {
    it('a walk with no entry points visits nothing and fails the visited-files floor', () => {
      const empty = computeElectronReach([], loadCompilerOptions())
      expect(empty.visitedFiles.size).toBe(0)
      expect(() =>
        assertAtOrAboveFloor(
          'electronReachLedger visited files',
          empty.visitedFiles.size,
          VISITED_FILES_FLOOR
        )
      ).toThrow(/electronReachLedger visited files/)
    }, 30000)
  })
})
