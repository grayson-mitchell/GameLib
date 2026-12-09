/**
 * The native depot install in flight (Phase 90.1, 90.1-22, D-08). Scheduled: `deletedBy: 95`. Its last caller is the
 * bridge install (`bridgeInstallDriver.ts`, renamed in 95.2-14); the install route shell (`installRouteShell.ts`, 90.2) calls it for the
 * queue's native and bottle-native installs.
 *
 * The depot work is Rust's (`steaminstall_install`, 90.1-15): the client-ready gate, the `user-install` lease, the
 * target, the crash breadcrumb, the plan, the job and the breadcrumb clear. What stays here is the TS join over
 * `gameSession.nativeInstallsInFlight` (T-23-12, T-23-15, lifted from `gameInstallDepot.ts`), so `SteamGame.stop()`
 * and the bridge still see an install in flight, and the abort registration `stop()` reaches. An abort sends
 * `steaminstall_cancel` fire-and-forget (never awaited: the sidecar exit contract, T-90.1-66); Rust checks it between
 * its steps.
 *
 * `afterRun` is the caller's tail (the route shell's Mac Steam adoption tail). It runs inside the joined promise, after
 * the Rust op has returned (so the lease is already released, as the TS ordered it), so a caller that joins a live run
 * never runs it a second time (T-90.1-67).
 *
 * No timer, no handle and nothing at load (the sidecar exit contract).
 */
import { InstallArgs } from 'common/types'
import { InstallResult } from 'common/types/game_manager'
import { logWarning, LogPrefix } from 'backend/logger'
import type { AuthSessionRefusal } from './session/sessionTypes'
import { steaminstallCancel, steaminstallInstall } from './session/installShims'
import { parseInstallReply } from './session/installReplies'
import i18next from 'i18next'
import type { SteamGameHandle } from './router/steamGameHandle'

/** What `steaminstall_install` answers once narrowed: the result, and on a finished native route the `handoff`. */
export type InstallFlightReply = ReturnType<typeof parseInstallReply>

export interface InstallDepotOpts {
  targetSteamappsDirOverride?: string
  os: 'macos' | 'windows' | 'linux'
  pollerSource?: 'bottle' | 'bridge'
  signal?: AbortSignal
  /** The caller's tail, run once per run inside the joined promise, after the Rust op returned. */
  afterRun?: (reply: InstallFlightReply) => Promise<void>
}

/**
 * One native depot install for `steamGame.appId`, joined to a live run for the same app: the one `steaminstall_install`
 * call and the caller's tail, run through `runJoinedInstallFlight`.
 */
export async function installDepotDownload(
  steamGame: SteamGameHandle,
  args: InstallArgs,
  opts: InstallDepotOpts
): Promise<InstallResult> {
  return runJoinedInstallFlight(steamGame, opts.signal, async () => {
    const reply = await steaminstallInstall(steamGame.deps, {
      appId: steamGame.appId,
      os: opts.os,
      targetSteamappsDirOverride: opts.targetSteamappsDirOverride ?? null,
      pollerSource: opts.pollerSource ?? null,
      installArgs: { ...args }
    }).then(parseInstallReply, parseInstallReply)
    if (opts.afterRun) await opts.afterRun(reply)
    return reply.result
  })
}

/**
 * The in-flight join and abort scaffold, once (95.2-13, D-95.2-D): the install `run` for `steamGame.appId`, joined to a
 * live run for the same app. `installDepotDownload` and the bridge install driver (95.2-15, whose `run` is the whole
 * Rust flight: the op, the DRM tail and the owed finish) are its callers, so the T-23 lessons live in one place. Scheduled
 * with the bridge driver: `deletedBy: 96`.
 *
 * T-23-12 single-flight guard: if a LIVE entry already exists for this appId, join it (return its stored promise)
 * instead of starting a second run; the joiner's `run` is never invoked. The check and the registration below happen
 * synchronously before the run's first await, so a `stop()` issued at any point after this call finds the appId
 * registered (D-UAT-05).
 *
 * T-23-15 pause/resume abort-before-restart: an existing entry whose `aborted` flag is true (stop() was called) is
 * TEARING DOWN, not live. Await its settlement first (its `finally` cleanup has then run) before starting a fresh run,
 * so the prior and the resumed run never overlap.
 *
 * An abort (the registry's controller, which `SteamGame.stop()` fires) sends `steaminstall_cancel` fire-and-forget
 * (T-90.1-66, never awaited: the sidecar exit contract); Rust answers the run `abort` once it sees the cancel.
 *
 * `opts.reuseLiveSignal` (95.3-14, the bridge update): by default the flight replaces the registry's controller for the
 * app with its own. The update runs under the download queue's controller, which the queue's own cancel fires, so with
 * this option the flight uses a live (registered and not yet aborted) signal as it is: it listens to it and never
 * replaces it or deletes it in the `finally`. With none registered, or an aborted one, it creates and removes its own as
 * usual.
 */
export async function runJoinedInstallFlight(
  steamGame: SteamGameHandle,
  signal: AbortSignal | undefined,
  run: () => Promise<InstallResult>,
  opts?: { reuseLiveSignal?: boolean }
): Promise<InstallResult> {
  const existing =
    steamGame.deps.steamSession.gameSession.nativeInstallsInFlight.get(
      steamGame.appId
    )
  if (existing) {
    if (!existing.aborted) {
      // T-23-12: a LIVE install is already tracked for this appId; join it.
      return existing.promise
    }
    // T-23-15: the tracked entry is tearing down after a pause/cancel; wait for it to settle (its finally cleanup
    // deletes the entry) before a fresh run. Never rejects here: the prior run's rejection is not this caller's.
    await existing.promise.catch(() => undefined)
    // 59-REVIEW WR-03: a cancel that landed during the wait must stop here.
    if (signal?.aborted) return { status: 'abort' }
  }
  if (signal?.aborted) return { status: 'abort' }

  const runPromise = runRegisteredFlight(
    steamGame,
    signal,
    run,
    opts?.reuseLiveSignal === true
  )
  steamGame.deps.steamSession.gameSession.nativeInstallsInFlight.set(
    steamGame.appId,
    {
      promise: runPromise,
      aborted: false
    }
  )
  return runPromise
}

/**
 * The run whose promise `runJoinedInstallFlight` registers: the abort registration, the caller's `run`, and the
 * fail-safe cleanup (T-23-13). `reuseLiveSignal` listens to a live registered signal instead of replacing it, and then
 * leaves it registered (see `runJoinedInstallFlight`).
 */
async function runRegisteredFlight(
  steamGame: SteamGameHandle,
  signal: AbortSignal | undefined,
  run: () => Promise<InstallResult>,
  reuseLiveSignal: boolean
): Promise<InstallResult> {
  // 59-REVIEW WR-03: never register a fresh controller for a cancelled install; nothing is registered, so no finally
  // runs.
  if (signal?.aborted) return { status: 'abort' }
  const { appId } = steamGame
  const { aborts } = steamGame.deps
  const reused = reuseLiveSignal ? liveSignal(steamGame) : undefined
  const runSignal = reused ?? aborts.create(appId).signal
  // T-90.1-66: the cancel is fire-and-forget. Rust answers this run `abort` once it sees the cancel.
  const onAbort = (): void => {
    void steaminstallCancel(steamGame.deps, appId).catch(() => undefined)
  }
  runSignal.addEventListener('abort', onAbort, { once: true })

  try {
    return await run()
  } finally {
    runSignal.removeEventListener('abort', onAbort)
    // T-23-13: fail-safe cleanup on success, error, or cancel (including an unhandled throw or rejection); never
    // leaves this appId permanently blocked from a later re-install.
    steamGame.deps.steamSession.gameSession.nativeInstallsInFlight.delete(appId)
    // 59-REVIEW WR-02: a newer install may have registered its own provisioning controller during this run's
    // teardown; remove only ours. A reused signal is the queue's: it stays registered for the queue to remove.
    if (reused === undefined && aborts.getSignal(appId) === runSignal) {
      aborts.delete(appId)
    }
  }
}

/** The registry's signal for the app when it is live (registered and not yet aborted), else `undefined`. */
function liveSignal(steamGame: SteamGameHandle): AbortSignal | undefined {
  const { aborts } = steamGame.deps
  const registered = aborts.has(steamGame.appId)
    ? aborts.getSignal(steamGame.appId)
    : undefined
  return registered?.aborted === false ? registered : undefined
}

/**
 * Phase 54, per word since 90.3-06 (todo 15): maps a refused authenticated acquire to an install result. The four
 * sign-in words keep the not-signed-in copy and now offer Sign in (`errorAction: 'signIn'`); `client-not-ready` is a
 * dropped connection, so it reads the connection-dropped copy and offers Retry; `shutting-down` is the app quitting,
 * so the install ends quietly as an abort with no dialog. The Rust twin is `install::result_for_refusal`.
 */
export function installResultForRefusal(
  steamGame: SteamGameHandle,
  reason: AuthSessionRefusal
): InstallResult {
  logWarning(
    `SteamGame: appId ${steamGame.appId} install refused, no authenticated Steam session (${reason})`,
    LogPrefix.Steam
  )
  switch (reason) {
    case 'shutting-down':
      return { status: 'abort' }
    case 'client-not-ready':
      return {
        status: 'error',
        error: i18next.t(
          'gamelib:steam.download.error.connectionDroppedV2',
          'Steam servers dropped the connection.'
        ),
        errorAction: 'retry'
      }
    case 'not-signed-in':
    case 'token-absent':
    case 'token-unreadable':
    case 'logon-rejected':
      return {
        status: 'error',
        error: i18next.t(
          'gamelib:steam.download.error.notSignedIn',
          'You are not signed in to Steam, so this download could not start.'
        ),
        errorAction: 'signIn'
      }
    default: {
      const unreachable: never = reason
      throw new Error(`unknown refusal ${String(unreachable)}`)
    }
  }
}
