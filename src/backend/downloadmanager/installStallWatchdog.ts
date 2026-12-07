import type { AppRuntimeSlice } from 'backend/appRuntime'
import type { AbortRegistry } from 'backend/utils/aborthandler/aborthandler'
import { LogPrefix, logInfo, logWarning } from 'backend/logger'
import type { GameStatus } from 'common/types'

/**
 * 260817-dib: converts the DownloadManager's install bound from a TOTAL
 * DURATION ceiling to a NO-PROGRESS window. This module is runner-agnostic
 * and governs all five library managers (sideload, gog,
 * legendary, nile, steam) equally — it must never import anything from
 * `storeManagers/steam`.
 *
 * `withStallTimeout` re-arms its deadline only on an observed ADVANCE in the
 * `backendEvents` `progressUpdate-${appName}` payload (percent increased, or
 * the formatted `bytes` string changed) — never on event ARRIVAL. This
 * distinction is load-bearing: `steam/depot.ts` runs a 1s
 * `PROGRESS_HEARTBEAT_MS` interval that emits an honest ~0 MB/s
 * `progressUpdate` every second regardless of whether any chunk actually
 * landed. An arrival-armed watchdog would see that heartbeat and never trip
 * for a genuinely wedged Steam install — a non-vacuous, correctly computed
 * watchdog that guards nothing. Re-arming strictly on an advance keeps the
 * watchdog honest for Steam while leaving every other runner unaffected (they
 * never emit a heartbeat-without-progress in the first place).
 *
 * A runner that never reports progress at all (sideload today) degrades
 * exactly to the OLD fixed-ceiling behavior: the deadline is armed once, at
 * call time, and is never re-armed absent an observed advance.
 *
 * 260907-sxp: a trip now ALSO signals cancellation through the shared abort
 * registry (`backend/utils/aborthandler`), keyed by `appName` — the same key
 * every runner's install path registers under. This is redundancy
 * hardening, not a second source of truth: `downloadmanager/utils.ts`'s own
 * `finally` block already calls `callAbortController(appName)` one
 * microtask after a stall rejection reaches it, so this module no longer
 * depends on that ONE caller doing it. Registration is NOT guaranteed for
 * every runner — a sideload install registers no controller at all, and the
 * three CLI runners (gog/legendary/nile) are only registered while a
 * runner command is actually spawned — so the `hasAbortController` gate
 * below is load-bearing, not defensive decoration: an ungated
 * `callAbortController` would emit a false-alarm
 * `[ERROR][Backend] Aborting not possible` log on every sideload/CLI-gap
 * trip.
 *
 * 261205-cdu: the window is SUSPENDED while the install waits on a person.
 * GOG and Nile setup run inside the guarded `install()` and, on Windows, wait
 * on UAC prompts and a `Setup didn't finish` question. No abort controller is
 * registered there, so a trip during that wait could only misreport: it told
 * the user the install failed while GameLib was still asking them about it,
 * and the install kept running. The suspension is NOT a keepalive: no
 * `percent` or `bytes` advance is fabricated, and no timer exists at all
 * while suspended, so nothing can trip. When the last wait ends, the full
 * window re-arms. Only {@link whileAwaitingUser} emits the
 * `installAwaitingUser-${appName}` event, and the watchdog must already be
 * listening when the wait starts, which in the queue it always is, because
 * `install()` reaches setup only after its download.
 */
export const INSTALL_NO_PROGRESS_TIMEOUT_MS = 8 * 60 * 1000

/** Marker property stamped on the Error `withStallTimeout` rejects with. */
export interface StallError extends Error {
  isStall: true
  /** ms of no observed progress at the moment of the trip. */
  msSinceProgress: number
}

export function isStallError(err: unknown): err is StallError {
  return (
    !!err &&
    typeof err === 'object' &&
    (err as { isStall?: unknown }).isStall === true
  )
}

/**
 * Rejects with a {@link StallError} once `stallMs` elapses with no OBSERVED
 * ADVANCE in `backendEvents`'s `progressUpdate-${appName}` payloads. Any
 * advance (a higher `percent`, or a changed `bytes` string) re-arms the full
 * window. Transparent pass-through otherwise — resolves/rejects exactly as
 * `promise` would if it settles first. Always removes its listener and
 * clears its timer, on BOTH the resolve and the reject path. A wait reported
 * by {@link whileAwaitingUser} suspends the window for its span (261205-cdu).
 */
export async function withStallTimeout<T>(
  deps: {
    aborts: Pick<AbortRegistry, 'has' | 'call'>
  } & AppRuntimeSlice<'events'>,
  promise: Promise<T>,
  appName: string,
  stallMs: number,
  label: string
): Promise<T> {
  const eventName = `progressUpdate-${appName}` as const
  const waitEventName = `installAwaitingUser-${appName}` as const

  let timer: ReturnType<typeof setTimeout> | undefined
  let lastPercent = -1
  let lastBytes: string | undefined
  let armedAt = Date.now()
  // 261205-cdu: how many waits on the user are open, and when the first began.
  let awaitingDepth = 0
  let pausedAt = 0
  let rejectStall: (err: StallError) => void = () => {}

  const trip = () => {
    const msSinceProgress = Date.now() - armedAt
    const seconds = Math.round(msSinceProgress / 1000)

    // 260907-sxp — abort BEFORE reject, deliberately:
    // (a) `callAbortController` is synchronous, so signalling here is
    //     strictly EARLIER than the status quo, where the abort arrives one
    //     microtask after the rejection via `installQueueElement`'s
    //     `finally` (downloadmanager/utils.ts). It can never be later.
    // (b) the abort IS the cancellation act; the rejection is only the
    //     REPORT of it. Reporting failure before cancelling is exactly the
    //     ordering the todo criticises.
    // (c) rejecting first would yield control to the caller's `catch`
    //     before this module has done its own part — this module must not
    //     depend on what any particular caller chooses to do there.
    if (deps.aborts.has(appName)) {
      logInfo(
        `Stall watchdog aborting in-flight download for ${appName} after a trip (no progress for ${seconds}s)`,
        LogPrefix.DownloadManager
      )
      deps.aborts.call(appName)
    } else {
      logWarning(
        `Stall watchdog tripped for ${appName} but no abort controller is registered — nothing could be signalled`,
        LogPrefix.DownloadManager
      )
    }

    rejectStall(
      Object.assign(
        new Error(
          `${label}: no progress observed for ${seconds}s (no-progress bound ${Math.round(
            stallMs / 1000
          )}s)`
        ),
        {
          isStall: true as const,
          msSinceProgress
        }
      )
    )
  }

  const rearm = () => {
    clearTimeout(timer)
    armedAt = Date.now()
    timer = setTimeout(trip, stallMs)
    // Sidecar exit contract: this is a deadline on work, not work. A ref'd 8-minute timer held
    // an orphaned sidecar alive for that long after a Force Quit, because a Rust depot job whose
    // shell is gone never settles (phase 79 UAT-B item 19). The pending install is held by the
    // stdin pipe while the shell lives, and by nothing once it is gone, so the process drains.
    timer.unref?.()
  }

  const listener = (progress: GameStatus) => {
    const p = progress.progress
    if (!p) return
    const advanced =
      (p.percent !== undefined && p.percent > lastPercent) ||
      (p.bytes !== undefined && p.bytes !== lastBytes)
    if (!advanced) return
    if (p.percent !== undefined) lastPercent = p.percent
    if (p.bytes !== undefined) lastBytes = p.bytes
    // 261205-cdu: an advance during a wait on the user arms nothing; the wait's end re-arms.
    if (awaitingDepth > 0) return
    rearm()
  }

  // 261205-cdu: overlapping waits are counted, and an unmatched end is ignored.
  const waitListener = (awaiting: boolean) => {
    if (awaiting) {
      awaitingDepth++
      if (awaitingDepth !== 1) return
      clearTimeout(timer)
      timer = undefined
      pausedAt = Date.now()
      logInfo(
        `Stall watchdog paused for ${appName}: the install is waiting on the user`,
        LogPrefix.DownloadManager
      )
      return
    }
    if (awaitingDepth === 0) return
    awaitingDepth--
    if (awaitingDepth !== 0) return
    const seconds = Math.round((Date.now() - pausedAt) / 1000)
    logInfo(
      `Stall watchdog re-armed for ${appName} after ${seconds}s waiting on the user`,
      LogPrefix.DownloadManager
    )
    rearm()
  }

  const stallPromise = new Promise<never>((_resolve, reject) => {
    rejectStall = reject
    deps.appRuntime.events.on(eventName, listener)
    deps.appRuntime.events.on(waitEventName, waitListener)
    // Arm the initial timer at call time — a runner that never reports
    // progress (sideload) behaves exactly as the old fixed ceiling.
    rearm()
  })

  try {
    return await Promise.race([promise, stallPromise])
  } finally {
    clearTimeout(timer)
    deps.appRuntime.events.off(eventName, listener)
    deps.appRuntime.events.off(waitEventName, waitListener)
  }
}

/**
 * Runs `wait`, a span in which an install waits on the user (a UAC prompt, a setup question), with
 * the install's stall watchdog paused (quick 261205-cdu). Emits `installAwaitingUser-${appName}`
 * true before and false after, in a finally, so a rejecting wait still ends the pause. Creates no
 * timer and no handle. It is not progress: the watchdog re-arms its full window when the wait ends.
 */
export async function whileAwaitingUser<T>(
  deps: AppRuntimeSlice<'events'>,
  appName: string,
  wait: () => Promise<T>
): Promise<T> {
  const eventName = `installAwaitingUser-${appName}` as const
  deps.appRuntime.events.emit(eventName, true)
  try {
    return await wait()
  } finally {
    deps.appRuntime.events.emit(eventName, false)
  }
}
