/**
 * The bridge and bottle launch sequence after the route answer (D-04, 90.2-16): the live-monitor single-flight, the
 * bridge bottle's update gate then `launchBridgeGame`, the bottle-setup request, and the CrossOver pre-flight then
 * `tellBottledSteamToLaunch`, run on the route Rust handed back inside its adopted flight (`launchBridgeRouteInFlight`).
 * The location-based `launchBridgeRoute` moved out of `gameLaunch.ts`'s `launch()` went with it (90.2-25): Rust's
 * `steamlaunch_play` decides the route now. Phase 96 deletes this file when the bridge launch and bottle lifecycle port.
 */
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { addRecentGame } from 'backend/info/recentGames'
import { launchFlightEnd } from 'backend/launchrust/flights'
import { gateBridgeLaunchOnUpdate } from './bridgeLaunchUpdateGate'
import { tellBottledSteamToLaunch } from '../bottledSteam'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { launchBridgeGame } from '../gameBridgeLaunchGate'
import { notifyCrossoverRequired, sendLaunchDone } from './bridgeLaunchNotices'
import type { steamlaunchPlay } from '../session/launchShims'
import { launchBridgeWithoutSteam } from './directLaunchBridge'
import { liveLaunchPhase } from './livePhase'

/** A Play (or one-shot) answer that handed its adopted flight to the TS bridge branch: `{ route, flightId }`. */
export type PlayHandoff = Exclude<
  Awaited<ReturnType<typeof steamlaunchPlay>>,
  boolean
>

/** What a leader ends its flight with when its launch threw: every joiner reads it and rejects (`flights.ts`). */
const REJECTED_MARKER = { rejected: true } as const

/**
 * The TS bridge branch of a Play or one-shot "Launch without Steam" (D-16, 90.2-24): runs the handed route inside the
 * flight Rust adopted for it, records the recent game on a launch (`runDispatch` did, the Rust Play does it for every
 * other answer), and ends the flight exactly once in a `finally` (T-90.2-54): with the launch's boolean, or the
 * rejected marker when the branch threw. A lost `launch_flight_end` is logged and never changes the launch's result;
 * Rust releases the flight at sidecar EOF.
 */
export async function launchBridgeRouteInFlight(
  steamGame: SteamGameHandle,
  answer: PlayHandoff
): Promise<boolean> {
  let result: boolean | typeof REJECTED_MARKER = REJECTED_MARKER
  try {
    const launched = await runHandedRoute(steamGame, answer)
    result = launched
    if (launched) await recordRecentGame(steamGame)
    return launched
  } finally {
    await launchFlightEnd(steamGame.deps, {
      flightId: answer.flightId,
      result
    }).catch((error: unknown) => {
      logWarning(
        [
          `SteamGame: appId ${steamGame.appId}: ending the adopted Steam flight failed:`,
          error
        ],
        LogPrefix.Steam
      )
    })
  }
}

/** `addRecentGame` after a launch; a store-write failure never turns a launch into a failure (launchDispatch.ts). */
async function recordRecentGame(steamGame: SteamGameHandle): Promise<void> {
  await addRecentGame(steamGame.deps, steamGame.getGameInfo()).catch(
    (err: unknown) => {
      logWarning(
        ['dispatchSteamLaunch: addRecentGame failed:', err],
        LogPrefix.Steam
      )
    }
  )
}

/**
 * One handed route, run inside the adopted flight it came with (no flight end here). The bridge, bottled-Steam and
 * CrossOver-required routes first check for a live launch of the app (`liveLaunchPhase`: this sidecar's bottled-Steam
 * monitor, else the Rust bridged session): Rust's launch route answers its monitor questions from the session registry
 * only (90.2-20, 96.2-10 `SessionBottleMonitors`) and never sees the TS monitor, and a live one keeps owning the status
 * (quick/261024-gvu).
 */
async function runHandedRoute(
  steamGame: SteamGameHandle,
  answer: PlayHandoff
): Promise<boolean> {
  const { route } = answer
  if (route.kind === 'bridge-without-steam') {
    return launchBridgeWithoutSteam(steamGame, route, answer.flightId, (next) =>
      runHandedRoute(steamGame, next)
    )
  }
  const livePhase = await liveLaunchPhase(steamGame.deps, steamGame.appId)
  if (livePhase === 'unknown') {
    // Rust could not say whether a session is live (96.2 WR-02): dispatching could supersede a running game, so the Play
    // is refused and the tile settled, the same end a refused route takes.
    logWarning(
      `SteamGame: appId ${steamGame.appId} launch phase could not be read — not dispatching`,
      LogPrefix.Steam
    )
    sendLaunchDone(steamGame)
    return false
  }
  if (livePhase) {
    logInfo(
      `SteamGame: appId ${steamGame.appId} launch already ${livePhase} — not dispatching another`,
      LogPrefix.Steam
    )
    return true
  }
  if (route.kind === 'bridge') {
    if (route.retryAfterFailure) {
      logInfo(
        `SteamGame: appId ${steamGame.appId} bridge failed earlier this session but its bits live in ${route.bottle}; retrying the bridge launch, never bottled Steam`,
        LogPrefix.Steam
      )
    }
    if ((await gateBridgeLaunchOnUpdate(steamGame)) === 'abort') return false
    return launchBridgeGame(steamGame)
  }
  if (route.kind === 'crossover-required') {
    notifyCrossoverRequired(steamGame, 'bottled', route.preflight)
    sendLaunchDone(steamGame)
    return false
  }
  logInfo(
    `SteamGame: launching appId ${steamGame.appId} via the bottled Steam client`,
    LogPrefix.Steam
  )
  const result = await tellBottledSteamToLaunch(steamGame.deps, steamGame.appId)
  return result.status === 'done'
}
