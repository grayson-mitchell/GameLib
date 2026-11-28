/**
 * The single Steam launch dispatch shared by the sidecar `launch` handler
 * (`sidecar/steamFlowRegistration.ts`'s `handleLaunch`) and the `gamelib://`
 * deep-link handler (`protocol.ts`'s `is_installed` branch).
 *
 * WHY THIS IS A SHARED MODULE RATHER THAN A LINE INSIDE `handleLaunch`. Two
 * callers must produce the identical recent-games side effect on a
 * successful Steam launch, and duplicating that logic across two call sites
 * is how they drifted in the first place (D-35-19-06 / live-gate criteria 6
 * and 10): `handleLaunch`'s `runner === 'steam'` branch called
 * `game.launch()` and returned — deliberately bypassing `launcher.ts`'s
 * `launchEventCallback` (whose `existsSync`/`askForceUninstall` precheck
 * would wrongly abort a valid Steam launch, see that branch's own comment)
 * — but bypassing `launchEventCallback` also bypassed the ONE place that
 * called `addRecentGame`. `protocol.ts`'s deep-link branch never reached a
 * Steam title at all until this same plan widened `RUNNERS` to include
 * `'steam'`. This module is the single place that now decides what "a Steam
 * launch succeeded" means for the recent-games list, so both callers stay in
 * sync by construction rather than by convention.
 *
 * WR-03: this is also the single-flight point for Steam launches. A second
 * Play for the same appId (library card context-menu Play, grid card plus
 * GamePage, the `gamelib://launch` deep link, the SteamBridgeSetup fallback)
 * joins the first launch here, before `SteamGame.launch()`'s pre-routing or a
 * second `addRecentGame` runs, and the user sees one "already starting"
 * notification. A Play pressed during Restart Steam now joins that restart's flight, so its launch
 * never runs while Steam restarts (T-81-28). When the restart settles, the Play enters the flight
 * again for its own launch, so it is answered with its own result and not the restart's (quick
 * 261128-dtg).
 */

import type { AppRuntimeSlice } from 'backend/appRuntime'
import i18next from 'i18next'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { notify } from 'backend/dialog/dialog'
import { addRecentGame } from 'backend/info/recentGames'
import type LogWriter from 'backend/logger/targetWriter'
import type { ManagerDeps } from 'backend/services/types'
import {
  isSteamRestartFlightValue,
  type SteamRestartFlightValue
} from './restartFlightValue'

type LaunchDispatchDeps = Pick<
  ManagerDeps,
  | 'libraryManagers'
  | 'notifications'
  | 'sendFrontendMessage'
  | 'requestRustInvoke'
> & {
  stores: Pick<ManagerDeps['stores'], 'kvs'>
} & AppRuntimeSlice<'events' | 'launchFlights'>

/**
 * Launches a Steam title and, on success, records it as a recent game.
 *
 * Reads the Steam library manager from the injected `deps.libraryManagers`
 * (66.1), so this module holds no import edge into the
 * `launcher.ts <-> storeManagers/index.ts` seam.
 *
 * A launch that never started is not a recent game: on a `false` result this
 * returns `false` immediately and writes NO `games.recent` entry.
 *
 * The `addRecentGame` call is wrapped in its own try/catch. Recording a
 * recent game is bookkeeping; a store-write failure must never turn a
 * successful launch into a reported failure — so a rejection here is logged
 * and swallowed, and `dispatchSteamLaunch` still resolves `true`.
 */
export function dispatchSteamLaunch(
  deps: LaunchDispatchDeps,
  appName: string
): Promise<boolean> {
  return enterSteamFlight(deps, appName, () => runDispatch(deps, appName))
}

/**
 * Leads or joins the Steam flight for `appName` and answers `run`'s own result. A press that joined a
 * Restart Steam now is handed the restart's value (`STEAM_RESTART_FLIGHT_VALUE`, not a launch's
 * boolean); the restart ran no launch, so this enters the flight again, silently (the press was told
 * once), and leads its own launch or joins one another Play started meanwhile. The Play's body
 * therefore runs only after the restart's flight is given back (T-81-28), and it is never answered
 * `false` merely for having joined a restart (quick 261128-dtg).
 *
 * Each round waits for a restart leader to settle, and a round ends as soon as the press leads or
 * joins a launch, so the loop is bounded by the restarts the user starts. It uses no timer.
 */
async function enterSteamFlight(
  deps: LaunchDispatchDeps,
  appName: string,
  run: () => Promise<boolean>
): Promise<boolean> {
  let answer = await deps.appRuntime.launchFlights.singleFlightLaunch<
    boolean | SteamRestartFlightValue
  >('steam', appName, () => notifyAlreadyLaunching(deps, appName), run)
  while (isSteamRestartFlightValue(answer)) {
    logInfo(
      `dispatchSteamLaunch: appId ${appName} waited out a Restart Steam now; entering the Steam flight for its own launch (quick 261128-dtg)`,
      LogPrefix.Steam
    )
    answer = await deps.appRuntime.launchFlights.singleFlightLaunch<
      boolean | SteamRestartFlightValue
    >('steam', appName, () => undefined, run)
  }
  return answer
}

/**
 * Phase 81 D-05: the one-shot "Launch without Steam" from the refused-restart notice. Shares the
 * Steam single flight with Play (a second press joins and gets the "already starting" notice).
 * D-06: the per-game setting is never changed here, and its short-circuit in runDispatch stays
 * the single decision point on the Play path.
 *
 * The backend re-derives the direct-launch verdict at click time (T-81-24): a game that does not
 * qualify (Steam DRM, not launchable) answers false and nothing is launched. The Steam launch is
 * the thing that was just refused, so there is no Steam fallback here.
 */
export function dispatchSteamLaunchWithoutSteamOnce(
  deps: LaunchDispatchDeps,
  appName: string
): Promise<boolean> {
  return deps.appRuntime.launchFlights.singleFlightLaunch(
    'steam',
    appName,
    () => notifyAlreadyLaunching(deps, appName),
    async () => {
      const game = deps.libraryManagers.steam.getGame(appName)
      const verdict = await game.getDirectLaunchVerdict()
      if (!verdict.applies) {
        logInfo(
          `dispatchSteamLaunchWithoutSteamOnce: appId ${appName} does not qualify for a direct launch; nothing launched`,
          LogPrefix.Steam
        )
        return false
      }
      const launched = await game.launchWithoutSteam()
      if (!launched) return false
      try {
        await addRecentGame(deps, game.getGameInfo())
      } catch (err) {
        logWarning(
          ['dispatchSteamLaunchWithoutSteamOnce: addRecentGame failed:', err],
          LogPrefix.Steam
        )
      }
      return true
    }
  )
}

function notifyAlreadyLaunching(
  deps: LaunchDispatchDeps,
  appName: string
): void {
  try {
    logInfo(
      `dispatchSteamLaunch: appId ${appName} launch already in progress; joining it (WR-03)`,
      LogPrefix.Steam
    )
    const title = deps.libraryManagers.steam
      .getGame(appName)
      .getGameInfo().title
    notify(deps, {
      title,
      // Same call shape as the file's other i18next.t uses; the lint ceiling counts warnings.
      // eslint-disable-next-line import-x/no-named-as-default-member
      body: i18next.t(
        'gamelib:steam.bridge.alreadyLaunching',
        'This game is already starting. Wait for its window to open.'
      )
    })
  } catch (err) {
    logWarning(
      ['dispatchSteamLaunch: already-launching notice failed:', err],
      LogPrefix.Steam
    )
  }
}

async function runDispatch(
  deps: LaunchDispatchDeps,
  appName: string
): Promise<boolean> {
  const game = deps.libraryManagers.steam.getGame(appName)
  // quick 261117-q1t: the per-game `launchWithoutSteam` setting picks the launch; it shares
  // this single flight and the recent-games write. Unreadable settings count as off.
  let withoutSteam = false
  try {
    withoutSteam = (await game.getSettings()).launchWithoutSteam === true
  } catch (err) {
    logWarning(
      [
        'dispatchSteamLaunch: could not read launchWithoutSteam; using Steam:',
        err
      ],
      LogPrefix.Steam
    )
  }
  // Phase 81 D-06: the single decision point where the launch-without-Steam setting short-circuits
  // the adoption restart (the gate lives inside game.launch()).
  const launched = withoutSteam
    ? await game.launchWithoutSteam()
    : await game.launch(undefined as unknown as LogWriter)

  if (!launched) {
    return false
  }

  try {
    await addRecentGame(deps, game.getGameInfo())
  } catch (err) {
    logWarning(
      ['dispatchSteamLaunch: addRecentGame failed:', err],
      LogPrefix.Steam
    )
  }

  return true
}
