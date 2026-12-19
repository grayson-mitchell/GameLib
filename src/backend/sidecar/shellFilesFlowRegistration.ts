/**
 * Curated shell/files/diagnostics channel registration (Phase 34.3 Plans 01
 * and 02, D-14, REQ-34.3-01/REQ-34.3-02/REQ-34.3-05/REQ-34.3-06/REQ-34.3-13).
 *
 * Registers 1 of this slice's 22 channels onto platformApi's `ipcMain`
 * recorder, importing the REAL `backend/utils.ts` functions UNCHANGED
 * (`backend/utils/filesystem` was deleted by Phase 98 plan 98-08 with `checkDiskSpace`):
 *
 *   send (deps.ipc.on, 1; `removeFolder` deleted in Phase 72 D-09; `openSupportPage`/`openWeblate`/`openDiscordLink`/`openGithubSponsorsPage`/`openWikiLink` deleted in quick 261115-tk8; `openExternalUrl` moved to the Rust native router in Phase 83 plan 06 and `openLoginPage`/`openKofiPage`/`openWinePrefixFAQ`/`openSidInfoPage` in Phase 98 plan 98-05, `openFolder`/`showConfigFileInFolder`/`showItemInFolder` in Phase 98 plan 98-08 and `clearCache` in Phase 98.2 plan 98.2-23, see `nativeChannels.json`):
 *     - `clearAchievementCache` is NOT registered here: since 98.2-04 the Rust native router serves it
 *       (`src-tauri/src/gog_native.rs`)
 *     - `resetHeroic` -> `utils.ts`'s `resetHeroic(deps)`. Since Phase 82 plan 07 it is async
 *       and guarded: both targets are checked by the Rust safety guard before either is deleted,
 *       a refusal pushes a notice and does NOT relaunch or quit; no build-conditional branch
 *       is added here or in `utils.ts`; the `app.relaunch()` -> `app.quit()` ordering race
 *       is fixed entirely inside `platformApi` by plan 34.3-05 (`main.ts:813`)
 *
 *   invoke (deps.ipc.handle, 0): `pathExists` and `checkDiskSpace` moved to the Rust native router in Phase 98 plan 98-08
 *   (`checkDiskSpace`'s ASVS V5 control, the root-bearing path, is `gamelib_app::files::has_root`, pinned to goldens recorded from the
 *   zod `Path` schema).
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
 * `../process/appPaths`, `../dialog/dialog`, `../logger`, `./sidecarRpc`,
 * `node:path`, `graceful-fs`, and `common/types`.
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
import type { IpcRegistry } from './ipcRegistry'
import { resetHeroic } from '../utils'
import type { HostServices } from '../host'
import type { BootServices, StoreManagers } from '../services/types'

function logSendFailure(channel: string, error: unknown): void {
  console.warn(
    `[shellFilesFlowRegistration] ${channel} failed:`,
    error instanceof Error ? error.message : String(error)
  )
}

/**
 * Registers this module's 1 shell/files/diagnostics channel (1
 * send, no invoke; 98.2-23 moved `clearCache` to Rust, 98.2-04 moved `clearAchievementCache` to Rust, quick 261115-tk8 deleted five link-opener sends, Phase 72 D-09 deleted
 * `removeFolder`, Phase 83 plan 06 moved `openExternalUrl` to Rust, Phase 98
 * plan 98-05 moved the four fixed-page openers, plan 98-08 moved `openFolder`,
 * `showConfigFileInFolder`, `showItemInFolder`, `pathExists` and `checkDiskSpace`).
 * Called once from `handlers.ts` — this module owns no side effects at
 * import time beyond the imports above; the caller decides when
 * registration onto the handler registry happens.
 */
export function registerShellFilesFlows(deps: {
  ipc: Pick<IpcRegistry, 'on'>
  managers: Pick<StoreManagers, 'library'>
  appState: Pick<AppState, 'relaunch' | 'quit'>
  /** This boot's backend -> frontend push (66.4-15): a refused reset tells the user. */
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
  /** The sidecar -> Rust leg the safety guard asks (82-07). */
  requestRustInvoke: HostServices['requestRustInvoke']
}): void {
  // ── send (1) ────

  // Phase 98 (98-05): `openLoginPage`, `openKofiPage`, `openWinePrefixFAQ` and `openSidInfoPage` are native `app-shell` sends of the Rust
  // router (nativeChannels.json).

  // Phase 98 (98-08): `showConfigFileInFolder` is a native `app-shell` send of the Rust router (nativeChannels.json); its containment
  // is `gamelib_app::files::contained_path`, pinned to goldens recorded from `assertContainedPath`.

  // Phase 98 (98-08): `openFolder` and `showItemInFolder` are native `app-shell` sends of the Rust router (nativeChannels.json); the open
  // policy is `gamelib_app::files::classify_folder_target`, pinned to goldens recorded from `classifyFolderTarget`.

  // Phase 98.2 (98.2-23): `clearCache` is a native `app-shell` send of the Rust router (`clear_cache_native.rs`); its order of work
  // is `gamelib_app::clear_cache`, pinned to goldens recorded from the listener that stood here.

  // ── `clearAchievementCache` is a native `gog` send of the Rust router (Phase 98.2, 98.2-04).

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

  // Phase 98 (98-08): `checkDiskSpace` and `pathExists` are native `app-shell` invokes of the Rust router, so this module registers no
  // invoke channel any more.

  // Phase 98 (98-05, D-10): `getShellPath` is deleted (no renderer caller; the only other user of the expansion was a test).
}
