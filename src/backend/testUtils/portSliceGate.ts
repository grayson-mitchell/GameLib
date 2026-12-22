/**
 * The per-slice delete gate shared by the Phase 86 `infoPortComplete.test.ts` and the Phase 87
 * `engineWinePortComplete.test.ts` (87-03). Extracted unchanged in behaviour from the 86 gate: a
 * `SliceSpec` says what a port deleted, and `runSlice` turns it into the checks that fail if a deleted
 * TS file returns, a deleted identifier is named in non-test code, a TS `ipc.handle` or `ipc.on`
 * registers one of the slice's native channels, a rollback flag string appears anywhere under src/ or
 * src-tauri/src (no flag helper is built), or a store row the Rust host still needs is dropped from
 * storeTable.json.
 *
 * Like `infoPortGate`, this file lives outside `__tests__` so jest never runs it, and it names no
 * slice, channel or flag of its own: every name arrives in a `SliceSpec`. It reads the jest globals
 * (`it`, `expect`) the calling test file provides, and walks the repo once per importing test file.
 *
 * Floors (82 D-05). Measured 2026-11-22 (86-05, after the images_cache deletion) over non-test
 * .ts/.tsx/.rs files under src/ and meta/: 1329 files. The floor sits well under that so the later
 * 87-99 deletions cannot trip it; it only has to prove the walk read a real tree. Never lower it to
 * make a red run green. src-tauri/src held 66 .rs files and src/backend 612 .ts/.tsx files.
 */
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import {
  assertDeleted,
  assertKept,
  findIdentifiers,
  findRollbackFlag,
  findTsRegistrations,
  REPO_ROOT,
  walkStripped
} from 'backend/testUtils/infoPortGate'
import type { StrippedFile } from 'backend/testUtils/infoPortGate'
import { readFileSync } from 'fs'
import { join } from 'path'

// 800 -> 600 at Phase 98.5 plan 98.5-11 (2026-12-22): 98.5-09 and 98.5-10 deleted the Node sidecar backend and the
// rustInvoke contract with their tests, about 400 files; the src/ and meta/ walk read 750 afterwards.
export const SCANNED_FILES_FLOOR = 600
export const RUST_FILES_FLOOR = 40
// 400 -> 380 at the merge of main into phase/95 (2026-12-11): the Phase 91.2 Epic TypeScript deletion and the Phase
// 95-96.2 bridge deletions together left the engineWine survivors walk reading 390 production backend files.
// 380 -> 354 at Phase 97.3 plan 97.3-09: the plan deleted exactly 26 production backend files this walk reads (the TS bridge launch
// head, its direct-launch arm, their exclusive closure and the anonymous PICS client); it read 383 before and 357 after.
// 354 -> 347 at Phase 97.3 plan 97.3-13 (2026-12-15): the plan deleted exactly 7 production backend files this walk reads
// (bridgeSessionReactions.ts and its closure); it read 357 before and 350 after.
// 347 -> 317 at Phase 97.3 plan 97.3-14 (2026-12-15): the plan deleted exactly 30 production backend files this walk reads (the TS DRM
// mode, overlay and bridge runtime and what only they imported); it read 350 before and 320 after.
// 317 -> 316 at Phase 97.3 plan 97.3-16: the plan deleted the production files engineSync.ts, selectionView.ts and offlineRefusal.ts, of which this walk read one more than the other; measured 316.
// 316 -> 314 at 92.3-18: the plan deleted the production files nile/games.ts, library.ts, user.ts, setup.ts, constants.ts, windowsPostInstall.ts,
// umuGameId.ts and runnerLaunchArgv.ts, of which this walk read two more than the others; measured 314.
// 314 -> 297 at 92.3-20 (2026-12-17): the plan deleted production files this walk reads (the Launcher's dead members and what only they
// imported: launchAdapters.ts, knownFixLaunchReply.ts, launchrust/builders.ts and prepare.ts, info/recentGames.ts, the gog, humble and legendary
// config stores) and the 92.3-19 sign-in probe files are counted in the same measurement; measured 297.
// 297 -> 288 at Phase 93 plan 93-21 (2026-12-17): the plan deleted nine production files (backend/downloadmanager/ downloadqueue.ts,
// finishedList.ts, installStallWatchdog.ts, stores.ts and utils.ts, updateElement.ts moved, launchrust/knownFixes.ts and the three store flows.ts); measured 288.
// 288 -> 284 at Phase 93 plan 93-22 (2026-12-17): the four progress listener modules are deleted; measured 284.
// 284 -> 282 at Phase 98 plan 98-01 (2026-12-18): `sidecar/clipboardFlowRegistration.ts` and `appshell/appManagement.ts` are deleted; measured 282.
// 282 -> 280 at Phase 98 plan 98-05 (2026-12-18): `sidecar/devEpicCookieSweepRegistration.ts` and `constants/urls.ts` deleted; measured 280.
// 280 -> 278 at Phase 98 plan 98-06 (2026-12-18): `sidecar/dialogFlowRegistration.ts` and `utils/openDialog.ts` deleted; measured 278.
// 278 -> 277 at Phase 98 plan 98-06 (2026-12-18): `dialog/displayAck.ts` deleted; measured 277.
// 277 -> 275 at Phase 98 plan 98-07 (2026-12-18): `sidecar/storeEmbedFlowRegistration.ts` and `store/storeEmbedSeam.ts` deleted (the ten store-embed channels are native `app-shell` channels); measured 275.
// 275 -> 272 at Phase 98 plan 98-08 (2026-12-18): `utils/filesystem/{index,unix,windows}.ts` deleted (`checkDiskSpace` is a native `app-shell` invoke); measured 272.
// 272 -> 271 at Phase 98 plan 98-09 (2026-12-18): `enginewine/engineOnline.ts` deleted (`setEngineOnline`; the Rust connectivity owner sets the engine's online flag itself); measured 271.
// 271 -> 269 at Phase 98 plan 98-10 (2026-12-18): `gamedetails/overrides.ts` and `info/gameOverrides.ts` deleted (`getGameInfo` and `setGameMetadataOverride` are native `app-shell` channels); measured 269.
// 269 -> 268 at Phase 98.1 plan 98.1-04 (2026-12-19): `settingsMirrorResync.ts` deleted (the boot's settings mirror resync is Rust's); measured 268.
// 268 -> 267 at Phase 98.1 plan 98.1-05 (2026-12-19): `sidecar/gameSettingWrite.ts` deleted (`setSetting` writes through the Rust writer); measured 267.
// 267 -> 266 at Phase 98.1 plan 98.1-06 (2026-12-19): `enginewine/wineDiscovery.ts` deleted (its one caller, `getAlternativeWine`
// in `config.ts`, is gone); measured 266.
// 266 -> 265 at Phase 98.1 plan 98.1-17 (2026-12-19): `sidecar/settingsFlowRegistration.ts` deleted (every settings channel is native); measured 265.
// 265 -> 264 at Phase 98.1 plan 98.1-09 (2026-12-19): `appshell/language.ts` deleted (`changeLanguage` is a native `settings` send); measured 264.
// 264 -> 260 at Phase 98.1 plan 98.1-10 (2026-12-19): `runsForMe/{index,stores}.ts`, `info/crossover.ts` and
// `sidecar/enrichmentFlowRegistration.ts` deleted (the three compatibility-mark channels are native); measured 260.
// 260 -> 257 at 98.1-11 (2026-12-19): `sidecar/runnerMiscFlowRegistration.ts`, `utils/helperBinaries/index.ts` and `gogrust/presenceShims.ts` deleted (the four runner channels are native); measured 257.
// 257 -> 253 at 98.1-14 (2026-12-19): the engine and Wine fact modules deleted (no TS caller was left); measured 253.
// 253 -> 252 at 98.1-15 (2026-12-19): `sidecar/shortcutsResolvers.ts` is deleted; measured 252.
// 252 -> 251 at 98.2-01 (2026-12-19): `launchrust/funnelHooks.ts` is deleted with the launch hook channel; measured 251.
// 251 -> 250 at 98.2-04 (2026-12-19): `steam/bridge/directLaunchVerdictCore.ts` is deleted (the verdict view is Rust's); measured 250.
// 98.2-11 (2026-12-19): 250 -> 247, the TS uninstall files are deleted; measured 247.
// 98.2-13 (2026-12-19): 247 -> 245, two TS modules deleted with the TS import (measured 245).
// 98.2-16 (2026-12-20): 245 -> 243, `refreshShim.ts` and `humbleOwnership.ts` are deleted; measured 243.
// 98.2-17 (2026-12-20): 243 -> 242, `sidecar/steamFlowRegistration.ts` is deleted with the focus frame; measured 242.
// 98.2-20 (2026-12-20): 242 -> 239, `moveNative.ts`, `bridge/bridgeScan.ts` and `library/installReconcile.ts` are deleted; measured 239.
// 98.2-22 (2026-12-20): the TS update check (`utils/checkGameUpdates.ts`, `sidecar/installFlowRegistration.ts`) is deleted, with `downloads/updateElement.ts` (its last caller was `autoUpdate`), and `autoUpdateAttempts.ts` and `mirror/updateShims.ts`; 239 -> 234, measured 234.
// 98.2-23 (2026-12-20): 234 -> 230, `info/wiki.ts`, `gogrust/cacheShims.ts`, `legendaryrust/cacheShims.ts` and `nile/stores.ts`
// are deleted with the TS Clear Cache; measured 230.
// 230 -> 229 at 98.2-24 (2026-12-20): `sidecar/shellFilesFlowRegistration.ts` is deleted; measured 229.
// 98.3-03 (2026-12-21): 229 -> 225, `sidecar/steamAuthFlowRegistration.ts`, `gameRequirements.ts`, `bridge/bridgeInstallForm.ts` and `sweepInstallCopies.ts` are deleted (the three channels are native); measured 225.
// 98.3-07 (2026-12-21): 225 -> 224, `downloadHandOff.ts` is deleted with the queue's hand-off; measured 224.
// 98.3-08 (2026-12-21): 224 -> 223, `bridgeMaintenanceDriver.ts` is deleted (Verify is native); measured 223.
// 98.3-10 (2026-12-21): 223 -> 215, the TS Stop surface is deleted (`kill` is native): `gamedetails/dispatch.ts`,
// `gameDetailsFlowRegistration.ts`, `bridge/bridgeStopProbe.ts`, `launchEngineStep.ts`, `bestEffortKill.ts`,
// `sideloadrust/libraryShims.ts`, `enginewine/launch.ts` and `library/installPolling.ts`; measured 215.
// 98.3-12 (2026-12-21): 215 -> 208, the TS 32-bit recovery is deleted with its tests; measured 208.
// 98.3-13 (2026-12-21): 208 -> 196, the TS bridge install route is deleted with its tests; measured 196.
// 98.3-14 (2026-12-21): 196 -> 191, the session shim's lease side is deleted; measured 191.
// 98.3-16 (2026-12-21): 191 -> 184, the five dead bridge and ACF files are deleted; measured 184.
// 98.4-06 (2026-12-21): 184 -> 181, `quitHandler.ts`, `bridgeShims.ts` and `bridgeReplies.ts` are deleted; measured 181.
// 98.4-08 (2026-12-21): 181 -> 180, `protocol.ts` is deleted; 180 -> 161, the TS store routers and their tail are deleted; measured 161.
// 98.4-08 (2026-12-21): 161 -> 158, `gogrust/saveShims.ts` and `legendaryrust/libraryShims.ts` are deleted with the routers (the nile and gog
// library shims stay); measured 158.
// 98.4-08 (2026-12-21): 158 -> 156, `steam/session/launchShims.ts` and `launchReplies.ts` are deleted; measured 156.
// 98.4-08 (2026-12-21): 156 -> 154, `steam/titleSettings.ts` and `steam/metadataCapture.ts` are deleted; measured 154.
// 98.4-09 (2026-12-21): 154 -> 150, `appShellFlowRegistration.ts`, `appshell/themes.ts`, `appshell/releases.ts` and `launchrust/funnel.ts` are deleted; measured 150.
// 150 -> 145 at 98.4-10 (2026-12-21): the OAuth capture, its registration, the login seam, its install and the user agent helper are deleted; measured 145; 145 -> 144 the same day, `testUtils/ipcViews.ts` (only the deleted capture test imported it) goes too; measured 144.
// 144 -> 140 at 98.4-11 (2026-12-21): the releases fetch, the wine releases listener, the wine manager shim and the Epic sign-in shim are deleted; measured 140.
// 140 -> 20 at Phase 98.5 plan 98.5-11 (2026-12-22): 98.5-09 cut src/backend to the census KEEP list (29 code files,
// see meta/__tests__/sidecarBackendAbsent.test.ts, which pins the exact set); this walk reads 27 of them.
export const BACKEND_FILES_FLOOR = 20

export interface SliceSpec {
  /** Repo-relative TS files the port deleted. */
  deleted: readonly string[]
  /** Repo-relative paths that must survive the deletion (golden fixtures, kept modules). */
  kept?: readonly string[]
  /** Identifiers deleted with the slice; none may be named in non-test code under `identifierRoot`. */
  forbiddenIdentifiers: readonly string[]
  identifierRoot: string
  /** The rollback flag no fallback window was named for (D-13). */
  flag: string
  /** A manifest slice whose native channels must have no TS `ipc.handle` or `ipc.on`. */
  manifestSlice?: string
  /** The measured channel count of `manifestSlice`; the check fails below it. */
  channelsFloor?: number
  /** `storeTable.json` row keys that must outlive the TS store registration (D-29 row 5). */
  storeRowKeys?: readonly string[]
}

interface Manifest {
  channels: Record<string, { slice: string }>
}

const manifest = JSON.parse(
  readFileSync(
    join(REPO_ROOT, 'src', 'common', 'types', 'ipc', 'nativeChannels.json'),
    'utf8'
  )
) as Manifest

export const storeTable = JSON.parse(
  readFileSync(
    join(REPO_ROOT, 'src', 'common', 'types', 'ipc', 'storeTable.json'),
    'utf8'
  )
) as { rows: { key: string; kind: string; tsNames: string[] }[] }
export const storeTableKeys = storeTable.rows.map((r) => r.key)

export const tsWalk = walkStripped(['src', 'meta'])
export const flagWalk = walkStripped(['src', 'src-tauri/src'])
export const rustWalk = walkStripped(['src-tauri/src'], { ext: /\.rs$/ })

export const channelsOf = (slice: string): string[] =>
  Object.entries(manifest.channels)
    .filter(([, spec]) => spec.slice === slice)
    .map(([name]) => name)

/** Row keys in `wanted` that `table` does not list. */
export function missingStoreRows(
  table: readonly string[],
  wanted: readonly string[]
): string[] {
  return wanted.filter((k) => !table.includes(k))
}

export function runSlice(spec: SliceSpec): void {
  const underRoot: StrippedFile[] = tsWalk.files.filter((f) =>
    f.path.startsWith(`${spec.identifierRoot}/`)
  )

  // A sub-slice may delete no file (87-24: the wine core's TS reach is one shim and three scheduled
  // twins, none removed outright); jest refuses an empty `it.each` table, so the two lists that can be
  // empty are guarded, and that sub-slice's own describe states what it deleted by explicit assertion.
  if (spec.deleted.length > 0) {
    it.each(spec.deleted)('%s is deleted', (p) => {
      expect(() => assertDeleted([p])).not.toThrow()
    })
  }

  if (spec.kept && spec.kept.length > 0) {
    it.each(spec.kept)('%s is kept', (p) => {
      expect(() => assertKept([p])).not.toThrow()
    })
  }

  if (spec.forbiddenIdentifiers.length > 0) {
    it.each(spec.forbiddenIdentifiers)(
      `non-test code under ${spec.identifierRoot} never names %s`,
      (id) => {
        expect(findIdentifiers(underRoot, [id])).toEqual([])
      }
    )
  }

  if (spec.manifestSlice !== undefined) {
    const slice = spec.manifestSlice
    const channels = channelsOf(slice)
    it(`the ${slice} slice names at least ${spec.channelsFloor ?? 1} native channels`, () => {
      assertAtOrAboveFloor(
        `${slice} slice channels`,
        channels.length,
        spec.channelsFloor ?? 1
      )
    })
    it.each(channels)(
      `${slice}-slice channel %s has no sidecar ipc.on or ipc.handle`,
      (name) => {
        expect(findTsRegistrations(tsWalk.files, [name])).toEqual([])
      }
    )
  }

  if (spec.storeRowKeys && spec.storeRowKeys.length > 0) {
    it.each(spec.storeRowKeys)(
      'storeTable.json still lists the %s row',
      (key) => {
        expect(missingStoreRows(storeTableKeys, [key])).toEqual([])
      }
    )
  }

  it(`no ${spec.flag} rollback flag text survives in src/ or src-tauri/src`, () => {
    // The gate test files name the flag to forbid it, and live under __tests__ (not walked).
    expect(findRollbackFlag(flagWalk.files, spec.flag)).toEqual([])
  })
}
