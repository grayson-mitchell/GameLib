/**
 * Curated shell/files/diagnostics channel registration (Phase 34.3 Plans 01
 * and 02, D-14, REQ-34.3-01/REQ-34.3-02/REQ-34.3-05/REQ-34.3-06/REQ-34.3-13).
 *
 * Registers 13 of this slice's 22 channels onto platformApi's `ipcMain`
 * recorder, importing the REAL `backend/utils.ts` / `backend/utils/filesystem`
 * functions UNCHANGED:
 *
 *   send (deps.ipc.on, 10; `removeFolder` deleted in Phase 72 D-09; `openSupportPage`/`openWeblate`/`openDiscordLink`/`openGithubSponsorsPage`/`openWikiLink` deleted in quick 261115-tk8; `openExternalUrl` moved to the Rust native router in Phase 83 plan 06, see `nativeChannels.json`):
 *     - `openFolder` -> `classifyFolderTarget`: open a directory, reveal a file or bundle (Phase 72 D-07/D-08)
 *     - `openLoginPage` -> `shell.openExternal(epicLoginUrl)` (`main.ts:741`)
 *     - `openKofiPage` -> `shell.openExternal(kofiPage)` (`main.ts:744`)
 *     - `openWinePrefixFAQ` -> `shell.openExternal(wineprefixFAQ)` (`main.ts:748`)
 *     - `openSidInfoPage` -> `shell.openExternal(sidInfoUrl)` (`main.ts:751`)
 *     - `showConfigFileInFolder` -> inline two-branch body: `args[0] === 'default'`
 *       -> reveal `configPath`, else -> reveal the contained
 *       `gamesConfigPath/${appName}.json` (Phase 72 D-08; never opened)
 *     - `showItemInFolder` -> `utils.ts`'s `showItemInFolder(item)`, a
 *       SYNCHRONOUS function, not a promise (`main.ts:1106`)
 *     - `clearCache` -> `utils.ts`'s `clearCache(undefined)` (88.1-18: the version-change flag no longer reaches it; the pci.ids name caches it spared are Rust's now and `clearCache` does not empty them)
 *       + `pushFrontendMessage('refreshLibrary')` + (only when `args[0]` is
 *       truthy) `showDialogBoxModalAuto` called with NO `event` property
 *       (sidecar `send` listeners never have one — this takes the
 *       `sendFrontendMessage('showDialog', ...)` branch, `dialog.ts:23-31`,
 *       which never throws), reproducing `main.ts:787-803`'s exact body
 *     - `clearAchievementCache` -> `utils.ts`'s `clearAchievementCache(appName)`
 *       + `logInfo(...)` from `../logger` (`main.ts:805-811`)
 *     - `resetHeroic` -> `utils.ts`'s `resetHeroic(deps)`. Since Phase 82 plan 07 it is async
 *       and guarded: both targets are checked by the Rust safety guard before either is deleted,
 *       a refusal pushes a notice and does NOT relaunch or quit; no build-conditional branch
 *       is added here or in `utils.ts`; the `app.relaunch()` -> `app.quit()` ordering race
 *       is fixed entirely inside `platformApi` by plan 34.3-05 (`main.ts:813`)
 *
 *   invoke (deps.ipc.handle, 3):
 *     - `checkDiskSpace` -> `utils/filesystem`'s `getDiskInfo`/`isWritable`/
 *       `isAccessibleWithinFlatpakSandbox`, gated by the zod `Path` schema's
 *       `.parse()` — this throw-on-invalid-input IS the ASVS V5 control for
 *       this channel (T-34.3-01); it is preserved unchanged, never swapped
 *       for node's `path.parse` and never wrapped in a try/catch that would
 *       swallow the validation error (`main.ts:668-684`)
 *     - `getShellPath` -> `utils.ts`'s `getShellPath(path)` (`main.ts:1421`)
 *     - `pathExists` -> `graceful-fs`'s `existsSync(path)`, the same module
 *       `main.ts:27` imports it from (`main.ts:1461-1463`)
 *
 * A `send` channel registered with `deps.ipc.handle` (or the reverse) fails
 * 100% SILENTLY at runtime — no reject, no timeout, no console line (Phase 31
 * Pitfall 2, and the `sidecar-send-channels-fail-silently` project memory).
 * Every registration below was cross-checked against `main.ts`'s own
 * `addHandler`/`addListener` call for that exact channel before being written
 * (T-34.3-04).
 *
 * D-14 (curated-import discipline, inherited from Phase 30 D-08 -> 34.1 D-09
 * -> 34.2 D-04): import the UNDERLYING module, never a feature module's
 * `ipc_handler.ts`. This slice must be especially careful: `logger/ipc_handler.ts`
 * ALSO registers the already-ported `getLogContent` and `logError` (ported early
 * via 34.2-16) alongside three of this slice's channels, and
 * `utils/ipc_handler.ts` ALSO registers the already-ported `abort`/
 * `getSystemInfo`/`hasExecutable` PLUS four unported Phase 34.5
 * channels (`getLegendaryVersion`, `getGogdlVersion`, `getCometVersion`,
 * `getNileVersion`) — a side-effect import of either would double-register
 * channels this slice does not own (`dispatchSend` iterates ALL listeners for
 * a channel, so a duplicate registration duplicates every frontend log line)
 * and drag `backend/ipc` (which imports the real `electron`) into this
 * module's import graph. This module therefore imports only from `../utils`,
 * `../utils/filesystem`, `../schemas`, `../constants/urls`,
 * `../process/appPaths`, `../dialog/dialog`, `../logger`, `./sidecarRpc`,
 * `i18next`, `node:path`, `graceful-fs`, and `common/types`.
 *
 * Scope honesty (Phase 34.3 Plan 02): `resetHeroic` is narrower than its UI
 * copy claims — it deletes ONLY `configPath` (`config.json`) and
 * `gamesConfigPath` (`GamesConfig/`). The Steam token/library store, all 10
 * Humble stores, the download manager, and the Wine/wiki/crossover caches
 * all survive as siblings in `appFolder`. The dialog's "removes all Settings
 * and Caching" copy already overclaims in Electron; that is inherited,
 * out-of-scope UI copy, not a defect this plan introduces or fixes.
 *
 * Deliberately does NOT register:
 *   - `openWebviewPage`,
 *     `showAboutWindow` — Phase 34.1 channels already registered by
 *     `appShellFlowRegistration.ts`; the IPC registry holds an ARRAY of listeners per
 *     channel, so a second registration here would double-fire them.
 *   - `showLogFileInFolder` — lives in `logger/ipc_handler.ts`, ported by
 *     plan 34.3-04 into `loggerFlowRegistration.ts`.
 */

import type { AppState } from '../host/appState'
import type { OpenExternal } from '../host/openExternal'
import type { IpcRegistry } from './ipcRegistry'
import { classifyFolderTarget } from './openPolicy'
import { assertContainedPath } from './rendererPathGuard'
import {
  showItemInFolder as showItemInFolderImpl,
  getShellPath,
  getFileSize,
  clearCache,
  startLegendaryCleanup,
  clearAchievementCache,
  resetHeroic
} from '../utils'
import {
  getDiskInfo,
  isWritable,
  isAccessibleWithinFlatpakSandbox
} from '../utils/filesystem'
import { Path } from '../schemas'
import { existsSync } from 'graceful-fs'
import {
  epicLoginUrl,
  kofiPage,
  wineprefixFAQ,
  sidInfoUrl
} from '../constants/urls'
import { showDialogBoxModalAuto } from '../dialog/dialog'
import type { HostServices } from '../host'
import { logInfo, LogPrefix } from '../logger'
import i18next from 'i18next'
import type { DiskSpaceData } from 'common/types'
import type { ClearCacheDeps } from '../utils'
import type { BootServices, StoreManagers } from '../services/types'
import type { OnlineMonitor } from '../online_monitor'

function logSendFailure(channel: string, error: unknown): void {
  console.warn(
    `[shellFilesFlowRegistration] ${channel} failed:`,
    error instanceof Error ? error.message : String(error)
  )
}

/**
 * Registers this module's 13 shell/files/diagnostics channels (3 invoke + 10
 * send; quick 261115-tk8 deleted five link-opener sends, Phase 72 D-09 deleted
 * `removeFolder`, Phase 83 plan 06 moved `openExternalUrl` to Rust).
 * Called once from `handlers.ts` — this module owns no side effects at
 * import time beyond the imports above; the caller decides when
 * registration onto the handler registry happens.
 */
export function registerShellFilesFlows(deps: {
  ipc: Pick<IpcRegistry, 'on' | 'handle'>
  managers: Pick<StoreManagers, 'library'>
  stores: ClearCacheDeps['stores']
  /** The boot process runner (66.2); consumers converted by 66.2-05. */
  runner: BootServices['runner']
  dialogs: ClearCacheDeps['dialogs']
  appState: ClearCacheDeps['appState'] & Pick<AppState, 'relaunch' | 'quit'>
  openExternal: Pick<
    OpenExternal,
    'openExternal' | 'openPath' | 'showItemInFolder'
  >
  /** This boot's backend -> frontend push (66.4-15). */
  pushFrontendMessage: HostServices['pushFrontendMessage']
  sendFrontendMessage: HostServices['sendFrontendMessage']
  /**
   * The boot's store root: a removed reset drops the settings documents' mirror cells through it
   * (C-WR-01).
   */
  storeRoot: Pick<BootServices['storeRoot'], 'userData' | 'mirrors'>
  /**
   * The boot's paths (66.4-16): the config file and the per-game config folder, plus the app folder
   * and the roots the safety guard protects (82-07, D-11).
   */
  paths: Pick<
    BootServices['paths'],
    | 'configPath'
    | 'gamesConfigPath'
    | 'appFolder'
    | 'userHome'
    | 'heroicInstallPath'
    | 'defaultWinePrefixDir'
    | 'defaultWinePrefix'
    | 'sharedWinePrefix'
  >
  /** Settings, for the guard's protected roots (82-07). */
  config: Pick<BootServices['config'], 'getSettings'>
  /** The version-change cache clear waits for a connection (debug/gog-offline-empties-cache.md). */
  onlineMonitor: Pick<OnlineMonitor, 'runOnceWhenOnline'>
  /** The sidecar -> Rust leg the safety guard asks (82-07). */
  requestRustInvoke: HostServices['requestRustInvoke']
}): void {
  // ── send (10): the URL openers (constant URLs go straight to shell.openExternal) ────

  deps.ipc.on('openFolder', (_event: unknown, ...args: unknown[]) => {
    void (async () => {
      const target = args[0] as string
      const mode = await classifyFolderTarget(target, 'openFolder')
      if (mode === 'open') {
        await deps.openExternal.openPath(target)
      } else {
        deps.openExternal.showItemInFolder(target)
      }
    })().catch((error) => logSendFailure('openFolder', error))
  })

  deps.ipc.on('openLoginPage', () => {
    void Promise.resolve(deps.openExternal.openExternal(epicLoginUrl)).catch(
      (error) => logSendFailure('openLoginPage', error)
    )
  })

  deps.ipc.on('openKofiPage', () => {
    void Promise.resolve(deps.openExternal.openExternal(kofiPage)).catch(
      (error) => logSendFailure('openKofiPage', error)
    )
  })

  deps.ipc.on('openWinePrefixFAQ', () => {
    void Promise.resolve(deps.openExternal.openExternal(wineprefixFAQ)).catch(
      (error) => logSendFailure('openWinePrefixFAQ', error)
    )
  })

  deps.ipc.on('openSidInfoPage', () => {
    void Promise.resolve(deps.openExternal.openExternal(sidInfoUrl)).catch(
      (error) => logSendFailure('openSidInfoPage', error)
    )
  })

  // ── send (1): showConfigFileInFolder — reproduces main.ts:755-760's exact
  // two-branch body ─────────────────────────────────────────────────────────

  deps.ipc.on(
    'showConfigFileInFolder',
    (_event: unknown, ...args: unknown[]) => {
      try {
        const appName = args[0]
        const target =
          appName === 'default'
            ? deps.paths.configPath
            : assertContainedPath(
                deps.paths.gamesConfigPath,
                `${String(appName)}.json`,
                'showConfigFileInFolder'
              )
        deps.openExternal.showItemInFolder(target)
      } catch (error) {
        logSendFailure('showConfigFileInFolder', error)
      }
    }
  )

  // ── send (1): showItemInFolder — SYNCHRONOUS body (main.ts:1106), wrapped
  // in a plain try/catch rather than a promise `.catch()` ───────────────────

  deps.ipc.on('showItemInFolder', (_event: unknown, ...args: unknown[]) => {
    try {
      showItemInFolderImpl(deps, args[0] as string)
    } catch (error) {
      logSendFailure('showItemInFolder', error)
    }
  })

  // ── send (1): clearCache — reproduces main.ts:787-803's exact body. The
  // dialog is called with NO `event` property: sidecar `send` listeners
  // never have one, so `showDialogBoxModalAuto` always takes its
  // `sendFrontendMessage('showDialog', ...)` branch (`dialog.ts:23-31`),
  // which never throws. `refreshLibrary` rides the generic frontend_message
  // relay via `pushFrontendMessage` — zero new Rust arms ─────────────────────

  // The renderer sends `clearCache(false, true)` on every version change, so the next refresh
  // refetches what the new version reads differently. That refetch needs a connection: cleared
  // offline, the library is left empty with nothing to refill it (gog_library.json went from 10
  // games to 66 B on an offline first launch after an update, debug/gog-offline-empties-cache.md).
  // So the version-change clear waits for one (`runOnceWhenOnline` runs it at once when already
  // online). If the app closes first the clear is skipped and the caches stay as they were; the
  // next online refresh rewrites them. The clear a user asks for is not deferred.
  deps.ipc.on('clearCache', (_event: unknown, ...args: unknown[]) => {
    try {
      const showDialog = args[0]
      const fromVersionChange = args[1] === true
      // The refresh waits for the Rust cache clear to settle (WR-31): a clear that landed after the refresh stored the library
      // would erase it. `legendary cleanup` works on legendary's own files, not the stores the refresh writes, so it is not
      // waited for. clearCache's promise never rejects, so the push is the one thing left to guard.
      const clearAndRefresh = () => {
        const cleared = clearCache(deps, undefined)
        startLegendaryCleanup(deps)
        void cleared.then(() => {
          try {
            deps.pushFrontendMessage('refreshLibrary')
          } catch (error) {
            logSendFailure('clearCache', error)
          }
        })
      }
      if (fromVersionChange) {
        // Runs later than this handler's try block, so it needs a catch of its own.
        deps.onlineMonitor.runOnceWhenOnline(() => {
          try {
            clearAndRefresh()
          } catch (error) {
            logSendFailure('clearCache', error)
          }
        })
      } else {
        clearAndRefresh()
      }

      if (showDialog) {
        showDialogBoxModalAuto(deps, {
          title: i18next.t('box.cache-cleared.title', 'Cache Cleared'),
          message: i18next.t(
            'box.cache-cleared.message',
            'GameLib Cache Was Cleared!'
          ),
          type: 'MESSAGE',
          buttons: [{ text: i18next.t('box.ok', 'OK') }]
        })
      }
    } catch (error) {
      logSendFailure('clearCache', error)
    }
  })

  // ── send (1): clearAchievementCache — main.ts:805-811 ─────────────────────

  deps.ipc.on(
    'clearAchievementCache',
    (_event: unknown, ...args: unknown[]) => {
      try {
        const appName = args[0] as string
        void clearAchievementCache(deps, appName).then(() =>
          logInfo(
            'Achievement cache was cleared for game: ' + appName,
            LogPrefix.Backend
          )
        )
      } catch (error) {
        logSendFailure('clearAchievementCache', error)
      }
    }
  )

  // ── send (1): resetHeroic — main.ts:813. Calls utils.ts's guarded, async
  // resetHeroic (82-07); no build-conditional branch here or in utils.ts. The relaunch/quit
  // ordering race is fixed entirely inside platformApi by plan 34.3-05.
  // Real blast radius: deletes ONLY configPath + gamesConfigPath — every
  // other electron-store file in appFolder (Steam token/library, all 10
  // Humble stores, download manager, Wine/wiki/crossover caches) survives ──

  deps.ipc.on('resetHeroic', () => {
    // Async since 82-07: the guard answers from Rust. The listener returns at once; a failure
    // outside the guard's own refusal handling (which never throws) is logged here.
    void resetHeroic({
      appState: deps.appState,
      paths: deps.paths,
      config: deps.config,
      libraryManagers: deps.managers.library,
      storeRoot: deps.storeRoot,
      requestRustInvoke: deps.requestRustInvoke,
      sendFrontendMessage: deps.sendFrontendMessage
    }).catch((error) => logSendFailure('resetHeroic', error))
  })

  // ── invoke (3): filesystem/diagnostics ────────────────────────────────────

  deps.ipc.handle(
    'checkDiskSpace',
    async (_event: unknown, ...args: unknown[]): Promise<DiskSpaceData> => {
      // T-34.3-01 (mitigate): Path.parse is the zod schema's OWN validation —
      // it throws on an invalid path. This is the ASVS V5 control for this
      // channel; it must never be swapped for node's `path.parse` and must
      // never be wrapped in a try/catch that swallows the rejection.
      const parsedPath = Path.parse(args[0] as string)

      const { freeSpace, totalSpace } = await getDiskInfo(deps, parsedPath)
      const pathIsWritable = await isWritable(parsedPath)
      const pathIsFlatpakAccessible =
        isAccessibleWithinFlatpakSandbox(parsedPath)

      return {
        free: freeSpace,
        diskSize: totalSpace,
        validPath: pathIsWritable,
        validFlatpakPath: pathIsFlatpakAccessible,
        message: `${getFileSize(freeSpace)} / ${getFileSize(totalSpace)}`
      }
    }
  )

  deps.ipc.handle('getShellPath', async (_event: unknown, ...args: unknown[]) =>
    getShellPath(args[0] as string)
  )

  deps.ipc.handle('pathExists', async (_event: unknown, ...args: unknown[]) =>
    existsSync(args[0] as string)
  )
}
