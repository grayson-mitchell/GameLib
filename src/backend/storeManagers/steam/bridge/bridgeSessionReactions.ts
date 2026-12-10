import i18next from 'i18next'
import {
  sidecarInternalSendArgs,
  type SteamBridgeSessionEvent
} from 'common/types/ipc/sidecarInternal'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { notify } from 'backend/dialog/dialog'
import { publishOverlayExitNotice } from 'backend/enginewine/state'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import { relogDrmTrace } from '../gameDrmLaunch'
import type { SteamGameSessionState } from '../gameSessionState'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { STEAM_ENGINE_RUNNER } from '../engine/steamEngineDeps'
import { maybeNotifyDrmModeFailed } from './bridgeLaunchNotices'
import {
  isDirectLaunchEarlyExit,
  pushDirectLaunchNotice,
  reportDirectLaunchEarlyExit
} from './bridgeDirectLaunchOutcome'
import { drmStepError } from './drm/steamclientLayerMode'
import {
  macSteamConsoleLogPath,
  OVERLAY_ATTACH_DRM_TIMEOUT_MS,
  watchOverlayAttach
} from './overlay/overlayAttachWatch'
import { formatOverlayExitNoticeLine } from './overlay/overlayNotice'
import { isAbnormalOverlayExit } from './overlay/overlayPolicy'

/**
 * Phase 97 residue (96.2-14, D-06): the session-time reactions of the DRM, overlay and without-Steam arms, driven by the
 * one-way `steamBridgeSessionEvent` frames Rust's bridge session sends (96.2-09).
 *
 * Why it exists: the launch moves onto the Rust op (96.2-16), and Rust never calls TypeScript (95 D-03). The three arms'
 * own logic (the DRM trace re-log, the overlay attach watch and its abnormal-exit notice, the without-Steam early-exit
 * report and the launch-failure notices) stays TypeScript until Phase 97 ports it (D-06), so what the TS tail of
 * `gameBridgeWineLaunch.ts` did from the monitor's and the wine child's callbacks is done here, from the events. The
 * helpers it calls (overlay, DRM, direct-launch) are the existing ones, unchanged; only their caller moves.
 *
 * What it is not: it handles no deadline, no stop and no 96.2 effect. Those are Rust's. The frame is not the retired
 * `engineDeadlineFired` path (SC2). A launch failure of a plain bridge launch is Rust's too (the session mark and the
 * `steamBridgeSetupRequired` push); only the without-Steam and DRM notices are the residue's, and neither marks the app.
 *
 * Time: `atMs` on every event is milliseconds on the session's own clock, not wall time, so the windows here (the 15 s
 * early exit, the 30 s overlay exit) are decided from differences of `atMs`. The attach watch alone reads a wall time,
 * the moment the launch registered, because it matches Mac Steam's console log against it.
 *
 * Lifecycle: a launch registers its reactions with {@link expectBridgeSessionReactions} before it calls the op, keyed by
 * app id in the per-boot `SteamGameSessionState` (no module state); {@link bindBridgeSessionGeneration} fixes the
 * session's generation once the op answers. A later launch of the same app replaces the reactions and inherits the
 * older launch's generation as a floor, so a superseded session's late events are not the new launch's.
 *
 * Sidecar exit contract: every reaction runs at most once per launch; the one timer (the overlay exit grace) is
 * `unref`'d, so nothing here holds the event loop past stdin EOF, and the attach watch is the existing bounded,
 * abortable one.
 */

/**
 * Phase 60 (D-10): how long after the process monitor reports the game gone we wait for the wine wrapper's exit code
 * before deciding on lifetime alone.
 */
const OVERLAY_EXIT_GRACE_MS = 3000

/** What a launch hands the reactions: the arms it was prepared with (97's inputs). Every member is optional. */
export interface BridgeSessionArms {
  /** A DRM launch: the trace file to re-log once the game is gone. */
  drm?: { traceFile: string }
  /** True only where overlay tokens were applied to the launch: it gates the attach watch and the D-10 notice. */
  overlay?: boolean
  /** A launch without Steam: the early-exit report and the direct-launch failure notice. */
  withoutSteam?: boolean
  /** Wall time the launch started at, for the overlay attach watch's console-log match. Defaults to registration time. */
  launchStartedAt?: number
}

/** One launch's reactions: the table value in `SteamGameSessionState.bridgeSessionReactions`. */
export interface LaunchReactions {
  /** The launch's game handle: what the notices push through. */
  readonly steamGame: SteamGameHandle
  /** The generation of the older launch this one replaced; events at or below it are not this launch's. */
  readonly floor: number
  /** The session generation: adopted from the first event, fixed by {@link bindBridgeSessionGeneration}. */
  generation: number | undefined
  /** Runs one event of this launch. */
  react(event: SteamBridgeSessionEvent): void
}

function createReactions(
  steamGame: SteamGameHandle,
  arms: BridgeSessionArms,
  floor: number
): LaunchReactions {
  const { appId } = steamGame
  const launchStartedAt = arms.launchStartedAt ?? Date.now()

  // D-15: the DRM trace is re-logged once, when the game is gone.
  let relogged = false
  const relogOnce = () => {
    if (!arms.drm || relogged) return
    relogged = true
    relogDrmTrace(appId, arms.drm.traceFile)
  }

  // D-11: diagnostic only (no UI, no toast). The watcher is bounded, unref'd and abortable (sidecar exit contract); it
  // reads Mac Steam's console_log under the real HOME, the declared real-profile read arm. Never awaited.
  let attachStarted = false
  const startAttachWatch = () => {
    if (attachStarted || !arms.overlay) return
    attachStarted = true
    void Promise.resolve(
      watchOverlayAttach(
        {
          appId,
          consoleLogPath: macSteamConsoleLogPath(steamGame.deps.paths.userHome),
          launchStartedAt,
          // 60-UAT G2: the DRM helper hop attaches about 13 s in.
          ...(arms.drm ? { timeoutMs: OVERLAY_ATTACH_DRM_TIMEOUT_MS } : {})
        },
        { aborts: steamGame.deps.aborts }
      )
    ).catch(() => undefined)
  }

  // 87-54: the in-app push is Rust's, so it is awaited before the OS notification it precedes. A refused push is only
  // the missing in-app toast; the notification still goes out.
  const reportOverlayExit = async (): Promise<void> => {
    let pushed: unknown = false
    try {
      pushed = await publishOverlayExitNotice(steamGame.deps, {
        runner: STEAM_ENGINE_RUNNER,
        appName: appId
      })
    } catch (error) {
      logWarning(
        `SteamGame: appId ${appId} overlay exit notice could not be pushed: ${String(error)}`,
        LogPrefix.Steam
      )
    }
    logInfo(
      `SteamGame: appId ${appId} overlay exit notice surface=in-app pushed=${pushed === true}`,
      LogPrefix.Steam
    )
    notify(steamGame.deps, {
      title: i18next.t(
        'gamelib:steam.overlay.exit.title',
        'Game closed soon after starting'
      ),
      body: i18next.t(
        'gamelib:steam.overlay.exit.body',
        "The game exited within 30 seconds with the Steam overlay on. If this is a crash and keeps happening, try turning the overlay off in this game's settings: Run > Steam overlay."
      )
    })
  }

  // D-10: an overlay launch whose game vanishes within the window gets a text pointer to Run > Steam overlay
  // (orchestrator resolution 4: an inline button would need a settings deep link the app does not have). Never retries,
  // never changes settings. The order of the stop and the wrapper's settle does not matter: the first moment both are
  // known (or the grace passes) decides, once.
  let spawnedAtMs: number | undefined
  let firstMatchAtMs: number | undefined
  let stoppedAtMs: number | undefined
  let wrapperSettled = false
  let wrapperCode: number | undefined
  let overlayExitDecided = false
  let graceTimer: ReturnType<typeof setTimeout> | undefined
  const maybeReportOverlayAbnormalExit = (graceFired: boolean) => {
    if (!arms.overlay || overlayExitDecided) return
    if (stoppedAtMs === undefined) return
    if (!wrapperSettled && !graceFired) return
    overlayExitDecided = true
    if (graceTimer) clearTimeout(graceTimer)
    graceTimer = undefined
    if (
      !isAbnormalOverlayExit({
        firstMatchAt: firstMatchAtMs,
        stoppedAt: stoppedAtMs,
        wrapperCode
      })
    ) {
      return
    }
    logWarning(formatOverlayExitNoticeLine(appId), LogPrefix.Steam)
    void reportOverlayExit()
  }

  // The launch-failure notices of the arms the residue owns (`reportLaunchFailure`). A direct-launch failure must not
  // poison the bridge route and a DRM failure has its own notice (D-13): neither marks the app, and Rust marks nothing
  // for them either. A plain launch's failure is Rust's whole.
  let failureReported = false
  const reportLaunchFailure = (failure: string) => {
    if (failureReported) return
    failureReported = true
    if (arms.withoutSteam) {
      void pushDirectLaunchNotice(steamGame, 'direct-launch-failed')
      return
    }
    if (arms.drm) {
      maybeNotifyDrmModeFailed(
        steamGame,
        'bottle-stage',
        drmStepError('bottle-stage', 'wine launch failed: ' + failure).cause
      )
    }
  }

  let monitored: boolean | undefined
  let directExitDecided = false
  return {
    steamGame,
    floor,
    generation: undefined,
    react(event) {
      switch (event.event) {
        case 'spawned':
          spawnedAtMs = event.atMs
          monitored = event.monitored
          // With no process monitor there is no first match to wait for.
          if (!event.monitored) startAttachWatch()
          return
        case 'first-match':
          firstMatchAtMs ??= event.atMs
          startAttachWatch()
          return
        case 'launcher-settled':
          wrapperSettled = true
          wrapperCode = event.wrapperCode
          maybeReportOverlayAbnormalExit(false)
          // With a monitor, its stop is the game's end; the launcher exiting says nothing about the game.
          if (monitored === false) relogOnce()
          return
        case 'stopped': {
          relogOnce()
          if (arms.withoutSteam && event.endedOnItsOwn && !directExitDecided) {
            directExitDecided = true
            const startedAtMs = firstMatchAtMs ?? spawnedAtMs
            if (
              startedAtMs !== undefined &&
              isDirectLaunchEarlyExit(startedAtMs, event.atMs)
            ) {
              void reportDirectLaunchEarlyExit(
                steamGame,
                'bridge',
                event.atMs - startedAtMs
              )
            }
          }
          if (arms.overlay && stoppedAtMs === undefined) {
            stoppedAtMs = event.atMs
            if (!wrapperSettled && !overlayExitDecided) {
              graceTimer = setTimeout(
                () => maybeReportOverlayAbnormalExit(true),
                OVERLAY_EXIT_GRACE_MS
              )
              graceTimer.unref?.()
            }
            maybeReportOverlayAbnormalExit(false)
          }
          return
        }
        case 'launch-failed':
          wrapperSettled = true
          maybeReportOverlayAbnormalExit(false)
          relogOnce()
          reportLaunchFailure(event.failure)
          return
      }
    }
  }
}

/**
 * Registers the reactions of the launch about to call the op, replacing the app's earlier ones. Call it before the op,
 * so no event of the new session can arrive unregistered.
 */
export function expectBridgeSessionReactions(
  steamGame: SteamGameHandle,
  arms: BridgeSessionArms
): void {
  const table = steamGame.deps.steamSession.gameSession.bridgeSessionReactions
  const previous = table.get(steamGame.appId)
  const floor = previous?.generation ?? previous?.floor ?? -1
  table.set(steamGame.appId, createReactions(steamGame, arms, floor))
}

/**
 * Fixes the launch's session generation, once the op has answered. From then on only that generation's events run the
 * reactions. A no-op when the app has no registered reactions.
 */
export function bindBridgeSessionGeneration(
  steamGame: SteamGameHandle,
  generation: number
): void {
  const reactions =
    steamGame.deps.steamSession.gameSession.bridgeSessionReactions.get(
      steamGame.appId
    )
  if (reactions) reactions.generation = generation
}

/**
 * Wires Rust's `steamBridgeSessionEvent` frame to the registered reactions. The frame is shell-originated (not in the
 * renderer allow-list, T-96.2-31) and validated again here with its strict schema: a malformed one is dropped with one
 * warn line that carries none of its content. Read per frame, because the session state is built at boot after the
 * handlers are registered. Creates no timer or handle.
 */
export function registerBridgeSessionEvents(
  ipc: Pick<IpcRegistry, 'on'>,
  session: () => SteamGameSessionState
): void {
  ipc.on('steamBridgeSessionEvent', (_event: unknown, ...args: unknown[]) => {
    const parsed =
      sidecarInternalSendArgs.steamBridgeSessionEvent.safeParse(args)
    if (!parsed.success) {
      logWarning(
        'steamBridgeSessionEvent: malformed frame dropped',
        LogPrefix.Steam
      )
      return
    }
    const [event] = parsed.data
    const reactions = session().bridgeSessionReactions.get(event.appId)
    if (!reactions) return
    if (reactions.generation === undefined) {
      // Before the op answers, the first event newer than the replaced launch's generation names this launch's.
      if (event.generation <= reactions.floor) return
      reactions.generation = event.generation
    } else if (event.generation !== reactions.generation) {
      return
    }
    reactions.react(event)
  })
}
