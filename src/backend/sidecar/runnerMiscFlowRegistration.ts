/**
 * Curated runner-CLI-version + misc-tool + saves-sync + runtime-download + late-discovered channel
 * registration for the Tauri sidecar (Phase 34.5 Plans 34.5-07/34.5-12, REQ-34.5-06/REQ-34.5-07/
 * REQ-34.5-08/REQ-34.5-09; Phase 34.6 Plan 10, REQ-34.6-04/REQ-34.6-08/REQ-34.6-09).
 *
 * Plan 34.5-07 filled in 6 of this module's 11 declared channels: the four runner-CLI version
 * probes and the two Wine-runtime channels. Plan 34.5-12 Task 1 added the three "other" channels
 * (`callTool`, `egsSync`, `getGOGLinuxInstallersLangs`), bringing this module to 9/11; Task 2 added
 * the two saves-sync channels (`syncSaves`, `syncGOGSaves`) to complete it at 11/11. Phase 34.6
 * Plan 10 adds the last three of the phase's 24 late-discovered/deferred channels
 * (`getAchievements`, `getDefaultSavePath`, `getPlaytimeFromRunner`), bringing this module to
 * 14/14 — the phase's final port. Phase 87 Plan 17 (D-14) moved `isRuntimeInstalled` and Plan 18 `downloadRuntime` to
 * the Rust native router: 12 channels remain.
 *
 * D-14 ordering constraint (Phase 34.6 CONTEXT.md): `getDefaultSavePath` MUST be ported before the
 * inherited legendary save-sync live-verification leg runs (live-gate step 7), or path resolution
 * fails. This plan is where that constraint is satisfied — it lands before the phase's gate-run
 * plan. `save_sync.ts:146`'s `getDefaultGogSavePaths`'s `app.getPath('documents')` call (reached
 * only when `game.isNative()`, inside the GOG branch) is already covered by `process/appPaths.ts`'s
 * `documents` case on darwin and linux (plan 34.5-01, REQ-34.5-01), so no new shim work is
 * required here. On win32 `save_sync.ts` reads Documents from the registry instead and
 * `appPaths`'s win32 `documents` arm throws (quick 261111-aq4).
 *
 * D-04 note, recorded here because this is where a future reader will actually find it:
 * `getCometVersion` is GOG's channel. `comet` is the GOG Galaxy Communication replacement,
 * gated on `gameInfo.runner === 'gog'` at `launcher.ts:973`.
 *
 * Declared channel list (12 total, all invoke — verified against `main.ts`,
 * `utils/ipc_handler.ts`, `tools/ipc_handler.ts`, and `wine/runtimes/ipc_handler.ts` by
 * 34.5-RESEARCH.md and this plan's own `<interfaces>` block; no send-kind channels in this
 * cluster):
 *
 *   invoke (deps.ipc.handle, 12):
 *     - `getLegendaryVersion`         -> utils/ipc_handler.ts:18 (DONE — plan 34.5-07)
 *     - `getGogdlVersion`             -> native `gog` slice since Phase 92.1 (92.1-04, D-21); no handle here
 *     - `getCometVersion`             -> utils/ipc_handler.ts:20 (DONE — plan 34.5-07; D-04's channel)
 *     - `getNileVersion`              -> utils/ipc_handler.ts:21 (DONE — plan 34.5-07)
 *     - `callTool`                    -> tools/ipc_handler.ts:25 (DONE — plan 34.5-12 Task 1)
 *     - `egsSync`                     -> native `legendary` slice since Phase 91.1 (91.1-21, D-22); no handle here
 *     - `getGOGLinuxInstallersLangs`  -> native `gog` slice since Phase 92.1 (92.1-04, D-21); no handle here
 *     - `syncSaves`                   -> main.ts:1263 (DONE — plan 34.5-12 Task 2)
 *     - `syncGOGSaves`                -> native `gog` slice since Phase 92.1 (92.1-09, D-21); no handle here
 *     - `downloadRuntime`             -> native `wine` slice since Phase 87 (87-18, D-14); no handle here
 *     - `isRuntimeInstalled`          -> native `wine` slice since Phase 87 (87-17, D-14); no handle here
 *     - `getAchievements`             -> main.ts:822-827 (DONE — Phase 34.6 Plan 10)
 *     - `getDefaultSavePath`          -> main.ts:1286-1290, delegates to save_sync.ts (DONE — Phase 34.6 Plan 10; D-14)
 *     - `getPlaytimeFromRunner`       -> main.ts:1495-1503 (DONE — Phase 34.6 Plan 10)
 *
 * Curated-import rule (inherited from every prior slice's D-08 -> D-09 -> D-04 -> D-14 -> D-02
 * lineage): the cluster plan that fills this module in imports the underlying logic modules
 * directly (`utils` runner-version getters, `tools/index.ts`, `wine/runtimes/runtimes.ts`, the
 * saves-sync module), and NEVER `main.ts`, `utils/ipc_handler.ts`, `tools/ipc_handler.ts`, or
 * `wine/runtimes/ipc_handler.ts` — those double-register these same channels onto Electron's real
 * `ipcMain` via `backend/ipc`'s `addHandler`/`addListener`, an Electron-only path this sidecar's
 * curated import graph must never reach. `utils/ipc_handler.ts` in particular ALSO registers
 * `abort`, `getSystemInfo`, `copySystemInfoToClipboard` and `hasExecutable` — those already belong
 * to already-completed slices and must never be double-registered from here.
 *
 * `callTool` reassignment (REQ-34.1-10 / 34.1 D-14): this channel originally sat in Phase 34.1's
 * slice-4 inventory purely because the inventory grouped channels by the Electron file they lived
 * in (`tools/ipc_handler.ts`). It is Wine tooling (`winecfg`/`runExe` dispatch — the winetricks
 * GUI branch was removed by Phase 45 D-17) — this phase's domain — and was reassigned here
 * rather than ported in 34.1.
 *
 * `documents` gray area (research Pitfall 1 / D-09): `process/appPaths.ts`'s `documents` case (plan
 * 34.5-01, REQ-34.5-01) was added anticipating GOG saves-sync's need for it, and CONTEXT.md/
 * RESEARCH.md both file the single `save_sync.ts:146 getPath('documents')` call site as reached
 * "via `syncGOGSaves`". Direct verification for this plan (`storeManagers/gog/library.ts:94`'s
 * `getGame()` + `storeManagers/gog/games.ts`'s `syncSaves()` method, both read in full) shows this
 * is NOT quite right: `syncGOGSaves`'s handler chain (`getGame(appName).syncSaves(arg, '',
 * gogSaves)`) never calls `getDefaultGogSavePaths` — it iterates the already-resolved `gogSaves`
 * array it was given. The actual (and only) caller of `getDefaultGogSavePaths` is the separate
 * `getDefaultSavePath` channel (`save_sync.ts:17-27`), which the frontend
 * (`SyncSaves/gog.tsx`'s `getLocations()`) invokes BEFORE `syncGOGSaves`, in its own round trip.
 * `getDefaultSavePath` is not one of this slice's 38 channels and remains genuinely unported after
 * this plan (confirmed: no sidecar registration module references it). The Discretion question
 * research resolved — `documents` belongs to the saves-sync domain, not shortcuts — still holds;
 * only the specific claim that `syncGOGSaves` itself is the live call path is corrected here. See
 * the SUMMARY for this plan for the full trace.
 */

import { isStore } from 'common/storeCapabilities'
import type { IpcRegistry } from './ipcRegistry'
import {
  getCometVersion,
  getLegendaryVersion,
  getNileVersion
} from '../utils/helperBinaries'
import type { Runner } from 'common/types'
import type { GOGCloudSavesLocation } from 'common/types/gog'
import type { Game } from 'common/types/game_manager'
import type { AppPaths } from '../process/context'
import type { ManagerDeps, StoreManagers } from '../services/types'
import { isEpicServiceOffline } from '../launchrust/launchUtils'
import type { RustInvokeDeps } from '../host/rustInvokeDeps'
import { logInfo, logWarning, LogPrefix } from '../logger'
import type { ProcessRunner } from '../process/types'
import { readWindowsShellFolder } from './knownFolders'
import { legendaryDefaultSavePath } from '../legendaryrust/saveShims'
import { gogDefaultSavePaths } from '../gogrust/saveShims'

/** What the runner-misc handlers read: the library managers, the process runner (reg.exe fallback) and the known folders. */
interface RunnerMiscDeps {
  runner: Pick<ProcessRunner, 'run'>
  managers: Pick<StoreManagers, 'library'>
  paths: Pick<AppPaths, 'knownFolder' | 'appFolder' | 'toolsPath'>
}

/**
 * The Documents folder the GOG default-save-path arm hands to Rust (92-22): the registry's redirected folder on win32
 * (`readWindowsShellFolder`, no guess when it cannot be read), the known Documents folder elsewhere, `null` when it
 * could not be read at all. The crate leaves out the locations that need it (T-92.1-35).
 */
async function readDocumentsFolder(
  deps: RunnerMiscDeps & RustInvokeDeps
): Promise<string | null> {
  try {
    if (process.platform === 'win32') {
      return (await readWindowsShellFolder(deps, 'Personal')) ?? null
    }
    return deps.paths.knownFolder('documents')
  } catch {
    return null
  }
}

/**
 * The cross-runner `getDefaultSavePath` dispatch (92.1-14, 92-22): legendary over `legendaryDefaultSavePath`, gog over
 * `gogDefaultSavePaths` with the Documents folder read here, every other runner `''`. Both Rust replies are answered as
 * they came; the channel itself goes native in 92.2, once the `''` arms are gone.
 */
async function getDefaultSavePath(
  deps: RunnerMiscDeps & RustInvokeDeps,
  appName: string,
  runner: Runner,
  alreadyDefinedGogSaves: GOGCloudSavesLocation[]
): Promise<unknown> {
  switch (runner) {
    case 'legendary': {
      const path = await legendaryDefaultSavePath(deps, appName)
      if (typeof path !== 'string') {
        throw new Error('legendary_default_save_path:bad-reply')
      }
      return path
    }
    case 'gog':
      return gogDefaultSavePaths(deps, [
        {
          appName,
          alreadyDefined: alreadyDefinedGogSaves,
          documents: await readDocumentsFolder(deps)
        }
      ])
    default:
      return ''
  }
}

/**
 * Registers this cluster's 7 invoke-kind channels. Called once from `handlers.ts` — this module
 * owns no side effects at import time; the caller decides when registration onto the handler
 * registry happens.
 *
 * The module is complete at 8 (10 before Phase 92.1 Plan 04 moved `getGogdlVersion` and `getGOGLinuxInstallersLangs` to the native `gog` slice, 11 before Phase 91.1 Plan 21 moved `egsSync` to the native `legendary` slice, 14 before Phase 87 Plans 17 and 18 moved `isRuntimeInstalled` and
 * `downloadRuntime` to the native `wine` slice, 12 before Plan 36 made `callTool` a scheduled resolver):
 * the three remaining runner-CLI-version probes (plan 34.5-07) and two saves-sync channels
 * (plan 34.5-12), plus the three late-discovered channels `getAchievements`,
 * `getDefaultSavePath` and `getPlaytimeFromRunner` (Phase 34.6 Plan 10, D-14).
 */
export function registerRunnerMiscFlows(
  deps: Pick<ManagerDeps, 'config' | 'onlineMonitor' | 'notifications'> &
    RunnerMiscDeps &
    RustInvokeDeps & {
      paths: Pick<AppPaths, 'publicDir'>
      ipc: Pick<IpcRegistry, 'handle'>
    }
): void {
  // ── Runner CLI version probes (main.ts / utils/ipc_handler.ts:18-21) ──────
  // Pure pass-through reads, exactly as the Electron source registers them — no caching, no
  // timeouts, no error wrapping the Electron path does not already have.
  const versionDeps = { libraryManagers: deps.managers.library }
  deps.ipc.handle('getLegendaryVersion', () =>
    getLegendaryVersion({
      runner: deps.runner,
      config: deps.config,
      paths: deps.paths
    })
  )
  // Phase 92.1 (92.1-04, D-21): `getGogdlVersion` is a native `gog` channel (the Rust `gog_version`, `gogdl --version` run through the
  // crate's runner); this module registers no handle for it (one owner, D-12).
  // D-04: `comet` is GOG's Galaxy Communication replacement, gated on
  // `gameInfo.runner === 'gog'` at `launcher.ts:973`.
  deps.ipc.handle('getCometVersion', () =>
    getCometVersion({
      runner: deps.runner,
      config: deps.config,
      paths: deps.paths
    })
  )
  deps.ipc.handle('getNileVersion', () => getNileVersion(versionDeps))

  // ── Wine runtime channels (wine/runtimes/ipc_handler.ts:4,6) ──────────────
  // No wave-1 precondition: `runtimePath` (`process/appPaths.ts`) resolves from
  // `toolsPath`, which in turn resolves through `appPaths`'s ALREADY-implemented `userData` case
  // — a reader should not add a spurious dependency on plan 34.5-01 for this cluster.
  // Phase 87 (87-17, 87-18, D-14): `isRuntimeInstalled` and `downloadRuntime` are native `wine`
  // channels now (the Rust `wine_runtime_is_installed` and `wine_runtime_download`); the sidecar
  // registers neither.

  // ── "Other" channels (tools/ipc_handler.ts:25, main.ts:840,1251) ──────────
  // Plan 34.5-12. `callTool` reassigned here from Phase 34.1 by REQ-34.1-10 / 34.1 D-14 — it is
  // Wine tooling (winecfg/runExe dispatch — the winetricks GUI branch was removed by Phase 45
  // D-17), not "misc" in domain, and only sat in slice 4's original inventory because that
  // inventory grouped channels by Electron file.
  // Phase 87 (87-36, D-23): `callTool` (winecfg, Run EXE) is a scheduled resolver (`sidecar/engineWineResolvers.ts`)
  // over the Rust `wine_tool_call` op, with the GOG offline-installer check, the library push and the final `done`
  // status run after it, in the TS order; this module registers no handle for it (one owner, D-06).

  // Phase 91.1 (91.1-21, D-22): `egsSync` is a native `legendary` channel (the Rust `legendary_egl_sync`, `legendary egl-sync` run
  // through the crate's runner); this module registers no handle for it (one owner, D-12).

  // Phase 92.1 (92.1-04, D-21): `getGOGLinuxInstallersLangs` is a native `gog` channel (the Rust `gog_linux_installer_languages`); this
  // module registers no handle for it (one owner, D-12).

  // ── Saves-sync channels (main.ts:1255,1263) ────────────────────────────────
  // Plan 34.5-12 Task 2.
  // Phase 92.1 (92.1-09, D-21): `syncGOGSaves` is a native `gog` channel (the Rust `gog_sync_saves`, one `gogdl save-sync` per location);
  // this module registers no handle for it (one owner, D-12).

  deps.ipc.handle('syncSaves', async (_event: unknown, ...args: unknown[]) => {
    const {
      arg = '',
      path: savesPath,
      appName,
      runner
    } = args[0] as {
      arg?: string
      path: string
      appName: string
      runner: Runner
    }

    // Scope boundary: saves-sync CONFLICT BEHAVIOUR is explicitly out of scope for this phase.
    // Both runners' sync paths use non-interactive CLI flags — legendary's `sync-saves` always
    // sets `-y` (storeManagers/legendary/games.ts:843-873) and gog's `save-sync` loop
    // (storeManagers/gog/games.ts:850-910) never prompts either — so no dialog/prompt is
    // reachable from either path; D-15's fire-and-forget-rejection landmine does not apply
    // here. This is a byte-faithful port of inherited Electron behaviour, not a redesign.
    if (isStore(runner, 'legendary')) {
      const epicOffline = await isEpicServiceOffline(deps)
      if (epicOffline) {
        logWarning(
          'Epic is offline right now, cannot sync saves!',
          LogPrefix.Backend
        )
        return 'Epic is offline right now, cannot sync saves!'
      }
    }
    if (!deps.onlineMonitor.isOnline()) {
      logWarning('App is offline, cannot sync saves!', LogPrefix.Backend)
      return 'App is offline, cannot sync saves!'
    }

    const output = await deps.managers.library[runner]
      .getGame(appName)
      .syncSaves(arg, savesPath)
    logInfo(output, LogPrefix.Backend)
    return output
  })

  // ── Late-discovered channels (main.ts:822-827,1286-1290,1495-1503) ────────
  // Phase 34.6 Plan 10 (REQ-34.6-04/08/09). Byte-equivalent ports of the three remaining
  // 34.5-49-preload-surface-audit "Late-discovered — owner Phase 34.6" channels.
  deps.ipc.handle(
    'getAchievements',
    async (_event: unknown, ...args: unknown[]) => {
      const appName = args[0] as string
      const runner = args[1] as Runner
      const lang = (args[2] as string | undefined) ?? 'en-US'
      const game: Game = deps.managers.library[runner].getGame(appName)
      return game.getAchievements?.(lang) ?? []
    }
  )

  // 92.1-14 (92-22): the per-runner dispatch is `getDefaultSavePath` above (legendary and gog over their Rust shims, the Documents
  // folder read TS-side); `save_sync.ts` has no caller. The channel goes native in 92.2 once the nile and sideload `''` arms are gone.
  deps.ipc.handle(
    'getDefaultSavePath',
    async (_event: unknown, ...args: unknown[]) => {
      const appName = args[0] as string
      const runner = args[1] as Runner
      const alreadyDefinedGogSaves = args[2] as GOGCloudSavesLocation[]
      return getDefaultSavePath(deps, appName, runner, alreadyDefinedGogSaves)
    }
  )

  // Preserve the two bare `return` statements (resolving `undefined`, never `null`/`0`) exactly —
  // a caller distinguishing "sync disabled" from "zero playtime" would break silently otherwise.
  deps.ipc.handle(
    'getPlaytimeFromRunner',
    async (
      _event: unknown,
      ...args: unknown[]
    ): Promise<number | undefined> => {
      const runner = args[0] as Runner
      const appName = args[1] as string
      const { disablePlaytimeSync } = deps.config.getSettings()
      if (disablePlaytimeSync) {
        return
      }
      if (isStore(runner, 'gog')) {
        return deps.managers.library['gog'].getGame(appName).getGOGPlaytime()
      }

      return
    }
  )
}
