/**
 * Debug play-here-other-device: the `steamPlayHere` handler body behind the "Playing on another
 * device" dialog's "Play here" button.
 *
 * The renderer sends the appId of the game it wanted to start; it is renderer input, so it is
 * re-validated here (the zod tuple has already checked the shape). The kick itself is account-wide
 * (the appId only picks the SteamGame whose helper path and runner the call borrows), and it is
 * `kickOtherSession` that decides what happened. This answers only whether the other device's play
 * claim is now gone, so the renderer may press Play again: true means go, false means the dialog
 * stays and nothing is launched. It never throws and never launches anything itself.
 *
 * Exit contract: no timers or handles, no work at import (the helper child is bounded by
 * `kickOtherSession`'s runner timeout).
 */
import { logWarning, LogPrefix } from 'backend/logger'
import {
  createSteamInstallAppRun,
  kickOtherSession,
  type OtherSessionDeps
} from './bridge/otherSessionPlaying'
import type { SteamGameHandle } from './router/steamGameHandle'

/** A Steam appId argument from the renderer: one to ten digits, as the zod tuple requires. */
const STEAM_APP_ID_ARG = /^\d{1,10}$/

export async function answerSteamPlayHere(
  getGame: (appId: string) => Pick<SteamGameHandle, 'deps'>,
  appId: unknown,
  /** Tests inject the platform, the helper-exists probe and the env; production passes nothing. */
  host: Pick<OtherSessionDeps, 'platform' | 'exists' | 'env'> = {}
): Promise<boolean> {
  if (typeof appId !== 'string' || !STEAM_APP_ID_ARG.test(appId)) return false
  try {
    const { deps } = getGame(appId)
    const result = await kickOtherSession({
      ...host,
      paths: deps.paths,
      run: createSteamInstallAppRun({ runner: deps.runner })
    })
    return result.ok
  } catch (err) {
    logWarning([`steamPlayHere failed appId=${appId}:`, err], LogPrefix.Steam)
    return false
  }
}
