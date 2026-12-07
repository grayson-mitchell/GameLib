/**
 * Update of a bridge-installed game (Phase 74, D-10..D-16): the chunk-level delta run through the
 * download queue's 'update' element, with pause, resume and cancel like an install.
 *
 * Order: refuse while running (before any network or disk work) -> resolve the install from the
 * raw ACF -> refuse an unresolvable branch -> register the abort controller and the in-flight
 * entry -> planning status (hero "Planning update…", WR-07) -> exact peak-disk check from the manifest-pair estimate -> steaminstall_download_depots
 * with `oldGidByDepot` (the delta) -> map the outcome -> GID-keyed follow-ups on done. A committed delta counts as done
 * even if the abort signal fired or the outcome says cancelled: commit is the point of no return. No retry here (D-16): a failure
 * before commit leaves the old build launchable, and the pipeline's own retries are all there is.
 * Quick 261122-rgi: `opts.optInDlc` (the complete set of opt-in DLC the user wants enabled) turns the
 * same job into an add/remove of that DLC's depots: the cached estimate is skipped (it was computed
 * without the change), the set reaches the estimate and the job as `chosenOptInDlc`, and a depot of
 * a DLC switched off is retired.
 * 90.1-23: the context, the estimate and the delta job are Rust ops reached through the steaminstall shims, each reply
 * narrowed fail-closed; the TS keeps the run's join, its abort registration and the follow-ups until the bridge ports (95).
 * Exit contract: no timers or handles are created here.
 */
import i18next from 'i18next'
import type { InstallResult } from 'common/types/game_manager'
import { Path } from 'backend/schemas'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { notify } from 'backend/dialog/dialog'
import { getFileSize, sendGameStatusUpdate } from 'backend/utils'
import { getDiskInfo } from 'backend/utils/filesystem'
import type { SteamGameHandle } from './router/steamGameHandle'
import { runBridgeUpdateFollowUps } from './bridge/bridgeUpdateFollowUps'
import {
  steaminstallBridgeUpdateContext,
  steaminstallCancel,
  steaminstallDownloadDepots,
  steaminstallEstimateUpdate
} from './session/installShims'
import {
  parseBridgeUpdateContext,
  parseDepotOutcome,
  parseEstimateReply
} from './session/installReplies'
import {
  getLastKnownSteamUpdateState,
  steamlibUpdateInvalidate
} from './mirror/updateShims'
import type { SteamUpdateEstimate } from './mirror/updateTypes'

/** The owner's PICS TTL: a cached estimate older than this is recomputed (relocated from `updateDetection.ts`, 90.1-23). */
const STEAM_UPDATE_PICS_TTL_MS = 600_000
/**
 * The hero's status context for the pre-transfer stretch (Phase 74, D-10, WR-07; relocated from
 * `depotRust/progressBridge.ts`, 90.1-23). Rust's progress mapper clears it with a plain 'updating' on `planned`.
 */
const STEAM_UPDATE_PLANNING_CONTEXT = 'steam-update-planning'

/** True while the bridge game's bottle runs it or a bridge launch is in flight (one source for update and verify). */
export function isBridgeGameRunning(steamGame: SteamGameHandle): boolean {
  const { deps, appId } = steamGame
  return (
    deps.steamLaunchRuntime.monitors.getBottleProcessMonitorPhase(appId) !==
      null || deps.steamSession.gameSession.bridgeLaunchesInFlight.has(appId)
  )
}

/** A cached estimate for the build detection currently sees, if still fresh. */
function freshCachedEstimate(
  steamGame: SteamGameHandle
): SteamUpdateEstimate | null {
  const state = getLastKnownSteamUpdateState(steamGame.deps, steamGame.appId)
  const e = state?.estimate
  if (
    e &&
    state?.targetBuild === e.targetBuild &&
    Date.now() - e.computedAt < STEAM_UPDATE_PICS_TTL_MS
  ) {
    return e
  }
  return null
}

export async function updateBridgeGame(
  steamGame: SteamGameHandle,
  opts?: { unattended?: boolean; optInDlc?: ReadonlySet<string> }
): Promise<InstallResult> {
  const { deps, appId } = steamGame
  const title = steamGame.getGameInfo().title || appId

  if (isBridgeGameRunning(steamGame)) {
    // A value, read in a log line and the update result, so rendered unescaped (quick 261204-bjt).
    return {
      status: 'error',
      error: i18next.t(
        'gamelib:steam.update.refusedRunning',
        'Quit {{title}} before updating it.',
        { title, interpolation: { escapeValue: false } }
      )
    }
  }

  const { nativeInstallsInFlight } = deps.steamSession.gameSession
  const existing = nativeInstallsInFlight.get(appId)
  if (existing) {
    // T-23-12: a live run is joined, never doubled.
    if (!existing.aborted) return existing.promise
    // T-23-15: a run tearing down settles first.
    await existing.promise.catch(() => undefined)
  }

  const run = runBridgeUpdate(
    steamGame,
    title,
    opts?.unattended === true,
    opts?.optInDlc
  )
  const entry = { promise: run, aborted: false }
  nativeInstallsInFlight.set(appId, entry)
  void run.then(
    () => release(),
    () => release()
  )
  function release() {
    if (nativeInstallsInFlight.get(appId) === entry) {
      nativeInstallsInFlight.delete(appId)
    }
  }
  return run
}

async function runBridgeUpdate(
  steamGame: SteamGameHandle,
  title: string,
  unattended: boolean,
  optInDlc?: ReadonlySet<string>
): Promise<InstallResult> {
  const { deps, appId } = steamGame
  const logUnattendedFailure = (
    phase: 'not started' | 'failed',
    reason: string
  ) => {
    if (unattended) {
      logInfo(
        `updateBridgeGame: appId ${appId} unattended=true update ${phase}: ${reason}`,
        LogPrefix.Steam
      )
    }
  }
  const clearStatus = () =>
    sendGameStatusUpdate(deps, {
      appName: appId,
      runner: 'steam',
      status: 'done'
    })

  const ctx = await steaminstallBridgeUpdateContext(deps, appId).then(
    parseBridgeUpdateContext,
    parseBridgeUpdateContext
  )
  if ('error' in ctx) {
    logUnattendedFailure('not started', ctx.error)
    return { status: 'error', error: ctx.error }
  }

  const known = getLastKnownSteamUpdateState(deps, appId)
  if (known?.reason === 'branch-unresolved') {
    const error = i18next.t(
      'gamelib:steam.update.branchUnknown',
      "GameLib can't see the {{branch}} branch of {{title}}, so it can't update it.",
      { branch: ctx.branch, title, interpolation: { escapeValue: false } }
    )
    logUnattendedFailure('not started', error)
    return { status: 'error', error }
  }

  const reused =
    deps.aborts.has(appId) && deps.aborts.getSignal(appId)?.aborted === false
  const signal = reused
    ? deps.aborts.getSignal(appId)
    : deps.aborts.create(appId).signal
  // The estimate and the delta job run in Rust (90.1-23): an abort sends `steaminstall_cancel`, which cancels the app's
  // tracked ops, without awaiting it; the run settles on what Rust answers.
  const onAbort = () => {
    void steaminstallCancel(deps, appId).catch(() => undefined)
  }
  signal?.addEventListener('abort', onAbort, { once: true })
  try {
    // WR-07: label the hero for the whole pre-transfer stretch; the progress bridge clears it
    // with a plain 'updating' once the Rust job reports `planned`.
    sendGameStatusUpdate(deps, {
      appName: appId,
      runner: 'steam',
      status: 'updating',
      context: STEAM_UPDATE_PLANNING_CONTEXT
    })
    // Quick 261122-rgi: a cached estimate was computed without the opt-in change, so skip it.
    const estimate =
      (optInDlc ? null : freshCachedEstimate(steamGame)) ??
      (await steaminstallEstimateUpdate(deps, {
        appId,
        ...(optInDlc ? { chosenOptInDlc: [...optInDlc] } : {})
      }).then(parseEstimateReply, parseEstimateReply))
    if ('error' in estimate) {
      if (signal?.aborted) {
        clearStatus()
        return { status: 'abort' }
      }
      logUnattendedFailure('not started', estimate.error)
      return { status: 'error', error: estimate.error }
    }
    if (signal?.aborted) {
      clearStatus()
      return { status: 'abort' }
    }

    const disk = await getDiskInfo(deps, Path.parse(ctx.steamappsDir))
    if (disk.freeSpace < estimate.peakBytes) {
      const error = i18next.t(
        'gamelib:steam.update.notEnoughDisk',
        'Not enough free space to update {{title}}: needs {{needed}} free, {{available}} available.',
        {
          title,
          needed: getFileSize(estimate.peakBytes),
          available: getFileSize(disk.freeSpace),
          interpolation: { escapeValue: false }
        }
      )
      logUnattendedFailure('not started', error)
      return { status: 'error', error }
    }

    // WR-02: an abort during the disk read sent a `steaminstall_cancel` that found no Rust op to
    // stop, so it is lost unless it is seen here. No await between this check and the job request.
    if (signal?.aborted) {
      clearStatus()
      return { status: 'abort' }
    }
    logInfo(
      `updateBridgeGame: appId ${appId} starting delta (branch ${ctx.branch}, oldManifest=${estimate.oldManifestAvailable})`,
      LogPrefix.Steam
    )
    if (optInDlc) {
      logInfo(
        `updateBridgeGame: appId ${appId} opt-in DLC set ${[...optInDlc].join(',') || 'none'}`,
        LogPrefix.Steam
      )
    }
    // `oldGidByDepot` (as `[depotId, gid]` pairs in ACF order) makes the job a chunk-level delta.
    const outcome = await steaminstallDownloadDepots(deps, {
      appId,
      opts: {
        os: 'windows',
        branch: ctx.branch,
        targetSteamappsDir: ctx.steamappsDir,
        installdir: ctx.installdir,
        defaultSteamPath: deps.config.getSettings().defaultSteamPath,
        oldGidByDepot: [...ctx.oldGidByDepot],
        ...(optInDlc ? { chosenOptInDlc: [...optInDlc] } : {})
      }
    }).then(parseDepotOutcome, parseDepotOutcome)

    // Commit is the point of no return: a committed delta is finished work whatever the abort
    // signal says, so its follow-ups (shim re-handover, redists, cache invalidation) must run. An
    // abort that raced an uncommitted job still reports cancelled (D-UAT-09).
    const committed = outcome.delta?.committed === true
    if (
      !committed &&
      (outcome.status === 'cancelled' || signal?.aborted === true)
    ) {
      clearStatus()
      return { status: 'abort' }
    }
    if (outcome.status === 'error') {
      logWarning(
        `updateBridgeGame: appId ${appId} failed: ${outcome.error}`,
        LogPrefix.Steam
      )
      logUnattendedFailure('failed', outcome.error ?? 'unknown')
      clearStatus()
      return {
        status: 'error',
        error: outcome.error,
        errorAction: outcome.errorAction
      }
    }

    const delta = outcome.delta
    const report = await runBridgeUpdateFollowUps(steamGame, {
      changedPaths: delta?.changedFiles ?? [],
      fullReconcile: !delta || delta.mode === 'file_fallback',
      bridgeBottleName: ctx.bridgeBottleName
    })
    if (report.errors.length > 0) {
      logWarning(
        `updateBridgeGame: appId ${appId} follow-ups reported ${report.errors.length} error(s)`,
        LogPrefix.Steam
      )
    }
    // A failure to forget the state is logged by kind and swallowed: the update is done, and a state left stale only
    // costs one more detection pass (as `invalidateSteamUpdateState` did).
    await steamlibUpdateInvalidate(deps, appId).catch((err: unknown) => {
      logWarning(
        `Steam: could not clear the update state for appId ${appId} (${err instanceof Error ? err.name : typeof err})`,
        LogPrefix.Steam
      )
    })
    clearStatus()
    notify(deps, {
      title,
      body: optInDlc
        ? i18next.t(
            'gamelib:steam.optInDlc.finished',
            'Optional content updated'
          )
        : i18next.t('gamelib:steam.update.finished', 'Update finished')
    })
    return { status: 'done' }
  } finally {
    signal?.removeEventListener('abort', onAbort)
    if (!reused && signal && deps.aborts.getSignal(appId) === signal) {
      deps.aborts.delete(appId)
    }
  }
}
