import {
  sidecarInternalSendArgs,
  type SteamBridgeSessionEvent
} from 'common/types/ipc/sidecarInternal'
import { logWarning, LogPrefix } from 'backend/logger'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import { relogDrmTrace } from '../gameDrmLaunch'
import type { SteamGameSessionState } from '../gameSessionState'
import type { SteamGameHandle } from '../router/steamGameHandle'

/**
 * Phase 97 residue (96.2-14, D-06): the session-time reactions of the DRM, overlay and without-Steam arms, driven by the
 * one-way `steamBridgeSessionEvent` frames Rust's bridge session sends (96.2-09).
 *
 * Why it exists: the launch moves onto the Rust op (96.2-16), and Rust never calls TypeScript (95 D-03). The three arms'
 * own logic (the DRM trace re-log, the overlay attach watch and its abnormal-exit notice, the without-Steam early-exit
 * report and the launch-failure notices) stays TypeScript until Phase 97 ports it (D-06), so what the TS tail of
 * `gameBridgeWineLaunch.ts` did from the monitor's and the wine child's callbacks is done here, from the events.
 *
 * What it is not: it handles no deadline, no stop and no 96.2 effect. Those are Rust's. The frame is not the retired
 * `engineDeadlineFired` path (SC2).
 *
 * Lifecycle: a launch registers its reactions with {@link expectBridgeSessionReactions} before it calls the op, keyed by
 * app id in the per-boot `SteamGameSessionState` (no module state); {@link bindBridgeSessionGeneration} fixes the
 * session's generation once the op answers. A later launch of the same app replaces the reactions and inherits the
 * older launch's generation as a floor, so a superseded session's late events are not the new launch's.
 *
 * Sidecar exit contract: every reaction runs at most once per launch; the one timer (the overlay exit grace) is
 * `unref`'d, so nothing here holds the event loop past stdin EOF.
 */

/** What a launch hands the reactions: the arms it was prepared with (97's inputs). Every member is optional. */
export interface BridgeSessionArms {
  /** A DRM launch: the trace file to re-log once the game is gone. */
  drm?: { traceFile: string }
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
  // D-15: the DRM trace is re-logged once, when the game is gone.
  let relogged = false
  const relogOnce = () => {
    if (!arms.drm || relogged) return
    relogged = true
    relogDrmTrace(steamGame.appId, arms.drm.traceFile)
  }
  return {
    steamGame,
    floor,
    generation: undefined,
    react(event) {
      if (event.event === 'stopped') relogOnce()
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
