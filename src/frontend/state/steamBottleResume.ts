import {
  installSteamGame,
  logSteamInstallDispatchFailure
} from 'frontend/state/InstallGameModal'
import { useSteamBottleSetup } from 'frontend/state/SteamBottleSetup'
import type { SteamBottleResumeInstall } from 'common/types/steam'

// quick 261223-ujg: the one-shot hand-off from "bottle ready" to "the install that triggered Setup".
// The Rust install route answers `deferredToSetup` and drops the queue entry, so nothing else will
// start that install: this replays it through the normal install path (which re-runs every route gate).
// Once only: `markReady` moves 'provisioning' -> 'ready' and a later call finds nothing to mark.
// A Play- or uninstall-triggered Setup carries no `resumeInstall` and ends at the ready notice.
const resumeDeferredInstall = async (
  appName: string,
  resume: SteamBottleResumeInstall
): Promise<void> => {
  const info = await window.api.getGameInfo(appName, 'steam')
  if (!info) {
    throw new Error('no game info for the deferred install')
  }
  // `path` stays '' because the bottle route always targets the bottle's own steamapps.
  await installSteamGame(
    appName,
    info,
    '',
    resume.forceWindowsViaBottle,
    resume.optInDlc
  )
}

export const handleSteamBottleProvisioned = (): void => {
  const session = useSteamBottleSetup.getState().markReady()
  if (!session?.resumeInstall) return
  const { appName, resumeInstall } = session
  // The appId only: never the game info, a path or the DLC list (T-34.13-08-05).
  window.api.logInfo(
    `quick 261223-ujg: the bottle is ready, resuming the install deferred to setup for appName "${appName}"`
  )
  resumeDeferredInstall(appName, resumeInstall).catch(
    logSteamInstallDispatchFailure(appName)
  )
}
