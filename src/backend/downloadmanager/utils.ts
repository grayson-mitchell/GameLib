import type { AppRuntimeSlice } from 'backend/appRuntime'
import { logError, logInfo, LogPrefix, logWarning } from 'backend/logger'
import { sendGameStatusUpdate } from '../utils'
import { isEpicServiceOffline } from 'backend/launchrust/launchUtils'
import type { AbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import {
  ButtonOptions,
  DMQueueElement,
  DMStatus,
  InstallParams,
  Runner
} from 'common/types'
import { InstallResult, InstallErrorAction } from 'common/types/game_manager'
import { isStore, storeCapabilities } from 'common/storeCapabilities'
import i18next from 'i18next'
import {
  notify,
  showDialogBoxModalAuto,
  type DialogBoxDeps,
  type NotifyDeps
} from '../dialog/dialog'
import type { OnlineMonitor } from '../online_monitor'
import pathModule from 'path'
import { existsSync, rmSync } from 'graceful-fs'
import type { AppPaths } from 'backend/process/context'
import { fetchRemoteKnownFixes } from 'backend/launchrust/knownFixes'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { gogRedistQueueElement } from 'backend/gogrust/libraryShims'
import { isTimeoutError } from 'backend/storeManagers/steam/withTimeout'
import {
  withStallTimeout,
  isStallError,
  INSTALL_NO_PROGRESS_TIMEOUT_MS
} from 'backend/downloadmanager/installStallWatchdog'
import { resolveGameTitle } from 'backend/utils/gameTitle'
import type { StoreManagers } from 'backend/services/types'

// Quick task 260905-mv5 (D-02): re-exported, unchanged name and signature,
// so this module's 3 existing jest.mock() callers (downloadqueue.test.ts,
// downloadQueueFlows.test.ts, utils.test.ts) keep working without
// modification. The implementation itself now lives in
// backend/utils/gameTitle.ts (a zero-runtime-import module) alongside its
// new Game-instance counterpart, resolveTitleForGame -- see that file's
// docstring for why the relocation was necessary (HAZARD B: this module
// imports FROM backend/utils.ts, so backend/utils.ts could not import
// resolveGameTitle back from here without closing a cycle).
export { resolveGameTitle }

/**
 * The GOG locations the download manager reads, derived from the boot's paths: gogdl's config folder and the redist folder. The
 * layout is the `gamelib-gog` crate's `GogPaths::derive` (`<appFolder>/gogdlConfig/heroic_gogdl`, `<toolsPath>/redist/gog`), and
 * `utils.test.ts` pins both strings. A local copy, not the GOG TypeScript's `deriveGogPaths`, because the manager no longer reaches
 * into that island (92.1-14, D-12).
 */
export function gogPaths(paths: Pick<AppPaths, 'appFolder' | 'toolsPath'>) {
  return Object.freeze({
    gogdlConfigPath: pathModule.join(
      paths.appFolder,
      'gogdlConfig',
      'heroic_gogdl'
    ),
    gogRedistPath: pathModule.join(paths.toolsPath, 'redist', 'gog')
  })
}

/**
 * The queue element that updates the GOG redistributables: Rust builds it (`gog_redist_queue_element`, D-12) from the library's
 * `gog-redist` entry. Passing no `queuedAppNames` asks for it unconditionally, so the answer is an element; a reply that is
 * not one rejects, with no TypeScript fallback.
 */
export async function createGogRedistElement(
  deps: RustInvokeDeps & { managers: Pick<StoreManagers, 'library'> }
): Promise<DMQueueElement> {
  const gameInfo = deps.managers.library.gog.getGame('gog-redist').getGameInfo()
  const element = await gogRedistQueueElement(deps, [{ gameInfo }])
  if (
    typeof element !== 'object' ||
    element === null ||
    !('params' in element) ||
    typeof element.params !== 'object' ||
    element.params === null
  ) {
    throw new Error('gog_redist_queue_element:bad-reply')
  }
  return element as DMQueueElement
}

/** What the queue element runners read: the library manager map (66.1, R3). */
type QueueElementDeps = {
  managers: Pick<StoreManagers, 'library'>
  onlineMonitor: Pick<OnlineMonitor, 'isOnline'>
  /** The boot-owned abort registry the terminal-error branch and the stall watchdog abort through (66.4-13). */
  aborts: Pick<AbortRegistry, 'has' | 'call'>
  /** The gog manifest directory is derived from these. */
  paths: Pick<AppPaths, 'appFolder' | 'toolsPath' | 'userData' | 'fixesPath'>
} & DialogBoxDeps &
  NotifyDeps &
  RustInvokeDeps &
  AppRuntimeSlice<'events'>
type LibraryManagerMap = StoreManagers['library']

/**
 * 2026-08-22 (D-09, REQ-37-03): `SteamGame`'s game-info getter
 * (`storeManagers/steam/games.ts`) can return `{} as GameInfo` -- so
 * `title` is `undefined` -- when the library mirror misses (an async-population race
 * before the owner's boot pull and READY frame fill it, since the persisted store fallback is gone as of 89-20;
 * unique to Steam: Legendary's equivalent getter loads its manifest
 * SYNCHRONOUSLY when the library entry is missing, and both GOG's and
 * Legendary's getters additionally carry an explicit `title: ''`
 * fallback of their own; Steam has neither). Root cause tracked, not fixed,
 * by
 * `.planning/todos/pending/2026-08-22-steam-getgameinfo-returns-empty-on-async-cache-miss.md`.
 *
 * Falling back to `appName` (the raw Steam appid) is deliberately WORSE
 * copy than a real title, but strictly more useful than the empty string
 * this used to render as on the install-failure dialog -- "The
 * installation of  failed" with a gap where the name belonged. Both
 * `installQueueElement` and `updateQueueElement` funnel through this one
 * resolver so it is impossible to fix the fallback on one queue element and
 * leave the other with the raw, unguarded destructure.
 *
 * Quick task 260905-luf: this is now a thin wrapper around `resolveGameTitle`
 * (260905-mv5: re-exported above from `backend/utils/gameTitle.ts`, its new
 * home), so there is exactly ONE fallback chain for every DownloadManager
 * title consumer, not two independently-maintained ones. Behaviour here is
 * byte-identical to before (no `fallback` argument is passed) -- the
 * install-failure dialog this function feeds still resolves
 * `live.title || appName`, nothing more.
 */
function resolveQueueElementTitle(
  library: LibraryManagerMap,
  runner: Runner,
  appName: string
): string {
  return resolveGameTitle(library, runner, appName)
}

/**
 * 260817-dib: D-01b (33-01) was originally a belt-and-suspenders bound
 * around the WHOLE `.install()` await in `installQueueElement` -- a TOTAL
 * DURATION ceiling. For Steam that await includes the entire depot download,
 * so it was never a stall detector: it was a hard ceiling on total install
 * duration, killing any native Steam install slower than 8 minutes end to
 * end regardless of whether it was still making progress.
 *
 * `INSTALL_NO_PROGRESS_TIMEOUT_MS` (re-exported from
 * `installStallWatchdog.ts`, imported here for the doc comment's sake) is
 * the SAME 480_000ms value, re-semantified as a NO-PROGRESS window,
 * re-armed by `backendEvents`' `progressUpdate-${appName}` payloads. Only
 * the clock's MEANING changed:
 *
 *  - The window must still clear the summed pre-download bound -- 50s
 *    `resolveSteamInstallTarget` (STEAM_PICS_TIMEOUT_MS*2) + up to 90s×3
 *    `buildDepotPlan` retries (STEAM_PICS_BULK_TIMEOUT_MS *
 *    PLAN_BUILD_MAX_ATTEMPTS) = ~320s worst case, because the pre-download
 *    phase emits NO progress at all -- the initial (call-time) arming of
 *    the window still bounds it exactly as D-01b originally intended.
 *  - The value is deliberately UNCHANGED from D-01b's original 8 minutes,
 *    so no runner gains any new false-trip risk -- only runs that were
 *    previously killed purely for taking too long (while still healthy) are
 *    now spared.
 *  - It sits comfortably above `steam/depot/stallTracker.ts`'s own 180s
 *    inner stall bound, so the depot layer's own honest give-up always gets
 *    to fire first rather than being pre-empted by this outer watchdog.
 *
 * Kept runner-agnostic (`installStallWatchdog.ts` imports nothing from
 * `storeManagers/steam`) per 33-RESEARCH -- a never-settling downstream
 * await for ANY runner (not just Steam) is still bounded, and a runner that
 * never reports progress (sideload today) degrades exactly to the OLD fixed
 * ceiling.
 */

async function installQueueElement(
  deps: QueueElementDeps,
  params: InstallParams
): Promise<{
  status: DMStatus
  error?: string | undefined
  deferredToSetup?: boolean
  handedOffToSteam?: boolean
}> {
  const {
    appName,
    path,
    installDlcs,
    sdlList = [],
    runner,
    installLanguage,
    platformToInstall,
    build,
    branch,
    // 34.13 review A-01 (D-17): the Steam "force Windows via bottle"
    // override. This destructure and the `.install()` literal below are a
    // FIXED field list — the object built at the call site is the ONLY thing
    // any runner's `install()` ever sees, so a field omitted here is silently
    // dropped between the renderer's `window.api.install(...)` and
    // `SteamGame.install(args)`. `tsc` cannot see the drop because the field
    // is optional on `InstallArgs`. Kept runner-agnostic (forwarded for every
    // runner, exactly like `build`/`branch`) — non-Steam managers ignore it.
    steamForceWindowsViaBottle,
    // Quick 261122-rgi: the opt-in DLC the user ticked. Same fixed-list rule as the field above:
    // a field omitted from the `.install()` literal is silently dropped.
    steamOptInDlc
  } = params
  const library = deps.managers.library
  const title = resolveQueueElementTitle(library, runner, appName)

  if (!deps.onlineMonitor.isOnline()) {
    logWarning(
      `App offline, skipping install for game '${title}'.`,
      LogPrefix.Backend
    )
    return { status: 'error' }
  }

  if (isStore(runner, 'legendary')) {
    const epicOffline = await isEpicServiceOffline(deps)
    if (epicOffline) {
      showDialogBoxModalAuto(deps, {
        title: i18next.t('box.warning.title', 'Warning'),
        message: i18next.t(
          'box.warning.epic.install',
          'Epic Servers are having major outage right now, the game cannot be installed!'
        ),
        type: 'ERROR'
      })
      return { status: 'error' }
    }
  }

  if (isStore(runner, 'gog')) {
    // Sometimes, a game manifest file already exists and that makes the installation
    // end as soon as it's started. We have to delete the file to prevent that issue.
    const manifestPath = pathModule.join(
      gogPaths(deps.paths).gogdlConfigPath,
      'manifests',
      appName
    )
    if (existsSync(manifestPath)) rmSync(manifestPath)
  }

  sendGameStatusUpdate(deps, {
    appName,
    runner,
    status: 'installing',
    folder: path
  })

  // Steam install is fire-and-forget via steam:// — the ACF poller owns all status
  // transitions. Suppress premature "Installation Started" toast for steam runners.
  if (!storeCapabilities[runner].installManagedExternally) {
    notify(deps, {
      title,
      body: i18next.t('notify.install.startInstall', 'Installation Started')
    })
  }

  const errorMessage = (error: string) => {
    logError(
      ['Installation of', params.appName, 'failed with:', error],
      LogPrefix.DownloadManager
    )
  }

  // WR-02/D-11 (33-01): the sidecar/native install path is Steam-focused —
  // the Epic/GOG DLC fan-out that a non-Steam install() call previously
  // silently dropped is an intentionally re-scoped boundary, not a bug. Log
  // it as a guarded/declared case rather than letting it vanish silently.
  if (
    !storeCapabilities[runner].installManagedExternally &&
    installDlcs &&
    installDlcs.length > 0
  ) {
    logWarning(
      `installDlcs (${installDlcs.length} DLC(s)) present for non-Steam runner '${runner}' — the Steam-focused install path does not fan these out; Epic/GOG DLC install is intentionally out of scope (WR-02/D-11).`,
      LogPrefix.DownloadManager
    )
  }

  let deferredToSetup = false
  // debug/steam-cancel-abort-thread-a: a cancelled native Steam install ALSO
  // never starts an ACF poller — runNativeDepotDownload (games.ts) returns
  // `{status: 'abort'}` on a cancelled outcome BEFORE reaching its
  // startInstallPolling call, which only runs on a successful outcome. If
  // nothing else clears the transient 'installing' badge for this case (the
  // same class of gap Phase 17's deferredToSetup exception below already
  // fixed for bottle guided-setup deferrals), the game is stuck showing
  // "downloading"/"installing" forever — the user-reported Thread A symptom.
  let wasAborted = false
  // 33-01/D-10: the settled terminal status, visible to the finally block
  // below (a plain `const { status }` destructure inside the try block would
  // be block-scoped and invisible down here). Also set from the catch block
  // and from a watchdog trip (Task 2) so all three failure modes
  // (never-settles / resolves error / throws) converge on the same
  // terminal-error surface.
  let status: DMStatus | undefined
  let installErrorReason: string | undefined
  // 37-02 (D-06/D-07): the classified affordance carried by the install
  // result actually returned — never re-classified here. Stays undefined
  // for the stall/watchdog/thrown-rejection catch-block paths below (none
  // of those go through classifyDepotError), which is correct: "no specific
  // affordance" for those cases, exactly as before this plan.
  let installErrorAction: InstallErrorAction | undefined
  try {
    downloadFixesFor(deps, appName, runner)

    const installResult: InstallResult = await withStallTimeout(
      deps,
      library[runner].getGame(appName).install({
        path: path.replaceAll("'", ''),
        installDlcs,
        sdlList: sdlList.filter((el) => el !== ''),
        platformToInstall,
        installLanguage,
        build,
        branch,
        // 34.13 review A-01: see the destructure above. Omitting this line
        // makes `SteamGame.install()`'s `overrideRequested` permanently
        // false and the whole D-17 contract inert, with a green suite and a
        // clean `tsc`.
        steamForceWindowsViaBottle,
        // Quick 261122-rgi: see the destructure above.
        steamOptInDlc
      }),
      appName,
      INSTALL_NO_PROGRESS_TIMEOUT_MS,
      'installQueueElement install stall watchdog'
    )
    const { status: resultStatus, error } = installResult

    deferredToSetup = installResult.deferredToSetup ?? false
    wasAborted = resultStatus === 'abort'
    status = resultStatus
    installErrorReason = error
    installErrorAction = installResult.errorAction

    if (resultStatus === 'error') {
      errorMessage(error ?? '')
    }

    return {
      status: resultStatus,
      deferredToSetup,
      handedOffToSteam: installResult.handedOffToSteam === true
    }
  } catch (error) {
    // 260817-dib: distinguish a genuine STALL trip (no observed progress
    // for the whole window) from an inner CM timeout (a stale-but-present
    // socket) from an ordinary install rejection, so the log/dialog gives a
    // more actionable reason -- but all three converge on the exact same
    // terminal-error path below.
    if (isStallError(error)) {
      // The log line (errorMessage below) is a STABLE English diagnostic
      // naming the observed no-progress window -- the live gate greps this
      // exact text, so it is deliberately NOT i18n'd.
      const observedSeconds = Math.round(error.msSinceProgress / 1000)
      const windowMinutes = Math.round(INSTALL_NO_PROGRESS_TIMEOUT_MS / 60000)
      status = 'error'
      installErrorReason = i18next.t('gamelib:box.error.install.stalled', {
        count: windowMinutes,
        defaultValue:
          'No download progress for {{count}} minutes — the install was stopped',
        defaultValue_one:
          'No download progress for {{count}} minute — the install was stopped'
      })
      errorMessage(
        `install stalled — no progress observed for ${observedSeconds}s (no-progress bound ${windowMinutes}m)`
      )
      return { status: 'error' }
    }
    // D-01b: distinguish a genuine watchdog trip from an ordinary install
    // rejection so the log/dialog gives a more actionable reason, but both
    // converge on the exact same terminal-error path below.
    installErrorReason = isTimeoutError(error)
      ? 'install did not settle — connection may be stale'
      : `${error}`
    status = 'error'
    errorMessage(installErrorReason)
    return { status: 'error' }
  } finally {
    // Steam: ACF poller emits the real done — suppress it here to prevent
    // the installing→done→installing badge flash (GAME-02).
    //
    // EXCEPTION (Phase 17): a bottle guided-setup deferral installed nothing and
    // started no poller, so nothing else will clear the transient 'installing'
    // badge — clear it here so the game doesn't appear stuck "installing".
    //
    // EXCEPTION (debug/steam-cancel-abort-thread-a): a cancelled native
    // install also started no poller — see wasAborted's doc comment above.
    //
    // EXCEPTION (WR-01/D-10, 33-01): a Steam install that settles (or
    // throws) as `status === 'error'` ALSO never starts an ACF poller —
    // nothing else would ever clear the badge, which is the visible half of
    // the G-30-02 live install-hang. Per D-03, this is paired with a
    // failure dialog below so the badge-clear and the user-facing failure
    // story land together as one coherent surface.
    // quick task 260816-vgc: a terminal install failure (watchdog trip,
    // resolved {status:'error'}, or a thrown/rejected install()) must abort
    // its OWN in-flight depot download, the same way a user Cancel already
    // does via downloadqueue.ts's stopCurrentDownload(). Without this, the
    // 8-minute watchdog above rejects only the OUTER await — the inner
    // install() run (and, for Steam, its chunk-stream loop) keeps running
    // and writing to disk unbounded. Observed live 2026-08-16: a HUMANKIND
    // install declared failed at 21:36:40 kept downloading for ~5 more
    // minutes, writing 4,486 orphaned files with no appmanifest_*.acf ever
    // written — see .planning/todos/pending/2026-08-16-orphaned-depot-
    // download-outlives-failure.md.
    //
    // `.stop(false)` is required IN ADDITION to `callAbortController` for
    // Steam: only SteamGame.stop() flips the in-flight entry's `aborted`
    // flag on `nativeInstallsInFlight` (games.ts). Without that flag, an
    // immediate retry would JOIN the still-tearing-down run instead of
    // starting a fresh one (games.ts installDepotDownload, ~L1388-1400).
    //
    // `.stop()` is gated to `runner === 'steam'` only — legendary's stop()
    // used to call killPattern('legendary') (removed in Phase 72 D-13; it now
    // kills only this app's tracked child). A stop() is still reserved for a
    // deliberate user Cancel rather than an automatic reaction to any
    // install error. `callAbortController` alone is the correct, targeted
    // kill for non-steam (gogdl/legendary) child processes and stays
    // runner-agnostic.
    if (status === 'error') {
      // 37-05 (REQ-37-04): MEASURED mechanism (37-05-SUMMARY.md) — for a
      // native Steam depot install, games.ts's runNativeDepotDownload
      // registers this appId's controller as its own first statement and
      // deletes it in its OWN `finally`, which always finishes before the
      // InstallResult reaches this function's `finally` below. By the time
      // this branch runs on that path, there is nothing left to abort by
      // construction — not a teardown race. hasAbortController asks before
      // telling, so only a GENUINE miss anywhere else still reaches
      // callAbortController's own ERROR log (see aborthandler.ts's doc
      // comment on hasAbortController for the other-callers rationale).
      if (deps.aborts.has(appName)) {
        logInfo(
          `Aborting in-flight download for ${appName} after terminal install failure`,
          LogPrefix.DownloadManager
        )
        deps.aborts.call(appName)
      } else {
        logWarning(
          `No in-flight download to abort for ${appName} — the install failed outside its abort controller's lifetime`,
          LogPrefix.DownloadManager
        )
      }
      if (storeCapabilities[runner].installManagedExternally) {
        library[runner]
          .getGame(appName)
          .stop(false)
          .catch((error: unknown) => {
            logWarning(
              `SteamGame.stop() failed while aborting in-flight download for ${appName}: ${error}`,
              LogPrefix.DownloadManager
            )
          })
      }
    }

    if (
      !storeCapabilities[runner].installManagedExternally ||
      deferredToSetup ||
      wasAborted ||
      status === 'error'
    ) {
      sendGameStatusUpdate(deps, {
        appName,
        runner,
        status: 'done'
      })
    }
    if (
      storeCapabilities[runner].installManagedExternally &&
      status === 'error'
    ) {
      // 37-02 (D-06/D-07): a 'signIn' affordance gets a single "Sign in to
      // Steam" button; every other value (including undefined) passes no
      // `buttons` at all — byte-identical to the dialog before this plan.
      // The renderer (DialogHandler) maps `action: 'steamSignIn'` to an
      // actual navigate('/login') call; onClick does not survive the
      // structured-clone IPC hop this dialog crosses, so it is never relied
      // on here.
      const buttons: ButtonOptions[] | undefined =
        installErrorAction === 'signIn'
          ? [
              {
                text: i18next.t(
                  'gamelib:box.error.install.signInToSteam',
                  'Sign in to Steam'
                ),
                action: 'steamSignIn'
              }
            ]
          : undefined
      showDialogBoxModalAuto(deps, {
        title: i18next.t('box.error.title', 'Error'),
        message: i18next.t(
          'gamelib:box.error.install.failed',
          'The installation of {{title}} failed: {{error}}',
          { title, error: installErrorReason || 'Unknown error' }
        ),
        type: 'ERROR',
        ...(buttons ? { buttons } : {})
      })
    }
  }
}

async function updateQueueElement(
  deps: QueueElementDeps,
  params: InstallParams
): Promise<{
  status: DMStatus
  error?: string | undefined
  handedOffToSteam?: boolean
}> {
  const { appName, runner } = params
  const library = deps.managers.library
  const title = resolveQueueElementTitle(library, runner, appName)

  if (!deps.onlineMonitor.isOnline()) {
    logWarning(
      `App offline, skipping update for game '${title}'.`,
      LogPrefix.Backend
    )
    return { status: 'error' }
  }

  if (isStore(runner, 'legendary')) {
    const epicOffline = await isEpicServiceOffline(deps)
    if (epicOffline) {
      showDialogBoxModalAuto(deps, {
        title: i18next.t('box.warning.title', 'Warning'),
        message: i18next.t(
          'box.warning.epic.update',
          'Epic Servers are having major outage right now, the game cannot be updated!'
        ),
        type: 'ERROR'
      })
      return { status: 'error' }
    }
  }

  sendGameStatusUpdate(deps, {
    appName,
    runner,
    status: 'updating'
  })

  notify(deps, {
    title,
    body: i18next.t('notify.update.started', 'Update Started')
  })

  const errorMessage = (error: string) => {
    logError(
      ['Update of', params.appName, 'failed with:', error],
      LogPrefix.DownloadManager
    )
  }

  let handedOffToSteam = false
  try {
    const result = await library[runner].getGame(appName).update({
      build: params.build,
      branch: params.branch,
      language: params.installLanguage,
      dlcs: params.installDlcs,
      dependencies: params.dependencies,
      unattended: params.unattended === true,
      // Quick 261122-rgi: same fixed-list rule as installQueueElement's literal.
      steamOptInDlc: params.steamOptInDlc
    })

    const { status } = result
    handedOffToSteam =
      result.status === 'done' &&
      'handedOffToSteam' in result &&
      result.handedOffToSteam === true

    if (status === 'error') {
      errorMessage('')
    }

    return { status, handedOffToSteam }
  } catch (error) {
    errorMessage(`${error}`)
    return { status: 'error' }
  } finally {
    // A Steam hand-off keeps 'updating' until the update poll sends the
    // terminal 'done' (74 UAT 17); every other path ends here.
    sendGameStatusUpdate(
      deps,
      handedOffToSteam
        ? { appName, runner, status: 'updating', managedBySteam: true }
        : { appName, runner, status: 'done' }
    )
  }
}

// quick 261026-avw (decision 6): every store fetches GameLib's known-fixes repo
// first; the fetch is Rust's (88-12, `knownfix_fetch_remote`), which owns the Heroic fallback and answers
// null whatever happened. The call can still reject (the shell not ready, the timeout), hence the catch.
function downloadFixesFor(
  deps: RustInvokeDeps,
  appName: string,
  runner: Runner
) {
  fetchRemoteKnownFixes(deps, appName, runner).catch((error) =>
    logWarning(
      `Known fixes fetch failed for ${appName}: ${error}`,
      LogPrefix.Backend
    )
  )
}

export { installQueueElement, updateQueueElement }
