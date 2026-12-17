/**
 * The bridge pre-launch update gate (Phase 74 D-04..D-07), split along user ruling 2 (90.1-25). It replaces
 * `updateLaunchPrompt.ts`: the decision and the ack moved to Rust, and what stays here is the TS half, which the bridge
 * launch branch calls before a bridge launch. 90.2-16 (ruling 8) moved it here from `steam/launchUpdateGate.ts`
 * unchanged: only the bridge launch branch calls it, so it lives with the bridge until Phase 96 ports that branch.
 */
// The warning count is a lint ceiling; this file's i18next.t calls follow launchDispatch.ts.
/* eslint-disable import-x/no-named-as-default-member */
import i18next from 'i18next'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { notify } from 'backend/dialog/dialog'
import { buildUpdateQueueElement } from 'backend/downloadmanager/updateElement'
import {
  steaminstallUpdatePromptAnswer,
  steaminstallUpdatePromptPlan
} from '../session/installShims'
import {
  parseUpdatePromptAnswer,
  parseUpdatePromptPlan
} from '../session/installReplies'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { steamlaunchRoute } from '../session/launchShims'

/**
 * Phase 74 D-04..D-07, split along user ruling 2 (90.1-25): the pre-launch update check for bridge games. Rust decides
 * (`steaminstall_update_prompt_plan`: the ACF bit-4 check, the in-flight and queued blocks, the bounded detection, the
 * ack read and the prompt copy) from the queue facts only this side holds; this side shows the notice or the
 * three-button dialog the plan names, adds the update to the queue when the answer asks for it, and records the answer
 * through `steaminstall_update_prompt_answer` (`dont-ask-again` writes the ack). Rust never calls the queue (D-04).
 *
 * Button 0 is Play anyway, so a dismissal, an OK-only fallback or any unexpected response launches the current build
 * and never queues an update. A malformed or rejected plan launches (the gate's no-update answer), and so does every
 * failure here, so Play never hangs on the network. Steam-registered games never reach this (D-07).
 */
async function gateBridgeLaunchOnUpdate(
  steamGame: SteamGameHandle
): Promise<'launch' | 'abort'> {
  try {
    const { deps, appId } = steamGame

    const inFlight =
      deps.steamSession.gameSession.nativeInstallsInFlight.get(appId)
    const queueInfo = deps.getDownloadQueue().getQueueInformation()
    const plan = await steaminstallUpdatePromptPlan(deps, {
      appId,
      inFlight: inFlight !== undefined && !inFlight.aborted,
      queuedUpdate: queueInfo.elements.some(
        (e) => e.type === 'update' && e.params.appName === appId
      ),
      queueRunning: queueInfo.state === 'running'
    }).then(parseUpdatePromptPlan, parseUpdatePromptPlan)

    if (plan.kind === 'abort-notice') {
      notify(deps, { title: plan.title, body: plan.body })
      return 'abort'
    }
    if (plan.kind !== 'ask') return 'launch'

    const { response } = await deps.dialogs.showMessageBox({
      type: 'question',
      title: plan.title,
      message: plan.message,
      buttons: [
        i18next.t('gamelib:steam.update.prompt.playAnyway', 'Play anyway'),
        i18next.t('gamelib:steam.update.prompt.updateNow', 'Update now'),
        i18next.t(
          'gamelib:steam.update.prompt.dontAskAgain',
          "Don't ask again for this build"
        )
      ],
      // Index 0, a dismissal (host maps null to cancelId) and an OK-only fallback all mean Play anyway.
      defaultId: 0,
      cancelId: 0
    })
    const answer =
      response === 1
        ? 'update-now'
        : response === 2
          ? 'dont-ask-again'
          : 'play-anyway'
    const reply = await steaminstallUpdatePromptAnswer(deps, {
      appId,
      targetBuild: plan.targetBuild,
      answer
    }).then(parseUpdatePromptAnswer, parseUpdatePromptAnswer)
    if (reply.kind !== 'queue-update') return 'launch'

    logInfo(
      `SteamGame: queueing update for appId ${appId} from the launch prompt`,
      LogPrefix.Steam
    )
    const queuedInfo = steamGame.findGameInfo()
    if (!queuedInfo) {
      logWarning(
        `SteamGame: no cached game info for appId ${appId}, cannot queue the update; launching`,
        LogPrefix.Steam
      )
      return 'launch'
    }
    await deps
      .getDownloadQueue()
      .addToQueue(buildUpdateQueueElement(queuedInfo, appId))
    return 'abort'
  } catch (error) {
    logWarning(
      `SteamGame: pre-launch update check failed, launching: ${String(error)}`,
      LogPrefix.Steam
    )
    return 'launch'
  }
}

/**
 * One press of Play behind the update gate. The Steam single flight is entered inside `play` (`steamlaunch_play`), so the
 * gate runs only for a press that no Play of the app is already past (97.3 review WR-62): a later press goes straight to
 * `play` and joins that flight, instead of asking about an update of the game that is launching. Presses that arrive
 * while the dialog is still open join the dialog (below).
 */
export async function playBehindUpdateGate(
  steamGame: SteamGameHandle,
  play: () => Promise<boolean>
): Promise<boolean> {
  const { playsInFlight } = steamGame.deps.steamSession.gameSession
  const { appId } = steamGame
  if (playsInFlight.has(appId)) return play()
  if ((await prepareBridgeLaunch(steamGame)) === 'stop') return false
  if (playsInFlight.has(appId)) return play()
  playsInFlight.add(appId)
  try {
    return await play()
  } finally {
    playsInFlight.delete(appId)
  }
}

/**
 * 97.3-02 (D-14): the one TS pre-step the router's `launch()` runs before `steamlaunch_play`. The gate needs the TS
 * download queue and `addToQueue`, and Rust never calls TS (95 D-03), so it stays here, run once per press.
 *
 * It gates only a Play that takes the bridge route (a live session, the native route and the bottled routes launch). The
 * read is `bridge-launch`, never `launch`: the full launch route runs the CrossOver pre-flight, which belongs inside the
 * Play's flight (97.3 review WR-63). The per-game Launch without Steam setting is not an exception (97.3 review WR-61): `steamlaunch_play`
 * falls back to the normal bridge launch when the direct verdict does not apply or the head finds Steam DRM late, which
 * this side cannot know before the Play, and the bits a direct bridge launch runs are the same ones an update replaces.
 * A second press while the first gate's dialog is open joins that gate (one dialog, one answer for both), through the
 * per-boot `updateGatesInFlight` map. Any failure of the pre-step (the route read, the queue read) answers `'launch'`,
 * so Play never hangs on the gate.
 */
async function prepareBridgeLaunch(
  steamGame: SteamGameHandle
): Promise<'launch' | 'stop'> {
  try {
    const { deps, appId } = steamGame
    if (!(await steamlaunchRoute(deps, appId, 'bridge-launch'))) return 'launch'
    const { playsInFlight, updateGatesInFlight } = deps.steamSession.gameSession
    // Another press got past its gate while this one read the route: this one only joins that Play (WR-62).
    if (playsInFlight.has(appId)) return 'launch'
    let gate = updateGatesInFlight.get(appId)
    if (!gate) {
      const run: Promise<'launch' | 'abort'> = gateBridgeLaunchOnUpdate(
        steamGame
      ).finally(() => {
        if (updateGatesInFlight.get(appId) === run) {
          updateGatesInFlight.delete(appId)
        }
      })
      updateGatesInFlight.set(appId, run)
      gate = run
    }
    return (await gate) === 'abort' ? 'stop' : 'launch'
  } catch (error) {
    logWarning(
      `SteamGame: pre-launch preparation failed, launching: ${String(error)}`,
      LogPrefix.Steam
    )
    return 'launch'
  }
}
