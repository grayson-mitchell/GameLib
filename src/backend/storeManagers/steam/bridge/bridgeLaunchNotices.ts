/**
 * The steamclient-layer DRM mode failure notice (D-13, 56-12), the one launch notice left of the TS bridge head
 * (`maybeNotifyDrmModeFailed`, its caller `bridgeSessionReactions.ts`). 97.3-09 deleted the rest of this file's exports
 * with the head that called them; the DRM and reactions seeds take this one with them.
 */
import i18next from 'i18next'
import { logInfo, LogPrefix } from 'backend/logger'
import { notify, showDialogBoxModalAuto } from 'backend/dialog/dialog'
import { formatDrmNoticeLine, type DrmStep } from './drm/steamclientLayerMode'
import { drmStepNoticeText } from '../gameDrmLaunch'
import type { SteamGameHandle } from '../router/steamGameHandle'

/**
 * D-13 (56-12): a steamclient-layer DRM mode step failed. Logs the
 * [bridge-notice] line on every attempt, and shows the dialog plus notify
 * once per (appId, step) per session, naming the failed step and its cause.
 * Does not launch, and has no fallback to the Phase 52 forwarder or to
 * bottled Steam. It never calls markBridgeFailedThisSession (RESEARCH A9 /
 * F10: that would send the next Play to bottled Steam) and never sends
 * steamBridgeSetupRequired, whose dialog offers the bottled fallback. The
 * cause in the body is the 56-04-normalised readable form; the log line
 * carries the tokenised form.
 */
export function maybeNotifyDrmModeFailed(
  steamGame: SteamGameHandle,
  step: DrmStep,
  cause: string
): void {
  logInfo(formatDrmNoticeLine(steamGame.appId, step, cause), LogPrefix.Steam)
  const key = `${steamGame.appId}|${step}`
  if (!steamGame.deps.steamLaunchRuntime.drmNotice.claim(key)) {
    return
  }
  const title = i18next.t(
    'gamelib:steam.bridge.drm.title',
    'This game could not start'
  )
  // Plain text (notify plus a MESSAGE frame, or showEngineDialog), so values render unescaped (quick 261204-bjt).
  const body =
    drmStepNoticeText(step) +
    ' ' +
    i18next.t('gamelib:steam.bridge.drm.detail', 'Details: {{cause}}', {
      cause,
      interpolation: { escapeValue: false }
    })
  notify(steamGame.deps, { title, body })
  // The failure usually lands while the game is in front. Bring GameLib up first, or the
  // dialog renders into a window nobody can see (display=unconfirmed in the 56-16 gate).
  steamGame.deps.appState.raiseMainWindow()
  const ackId = steamGame.deps.dialogs.displayAcks.newId()
  const appId = steamGame.appId
  steamGame.deps.dialogs.displayAcks.track(ackId, (result) => {
    logInfo(
      result.confirmed
        ? `[bridge-notice] appId=${appId} display=confirmed elapsedMs=${result.elapsedMs}`
        : `[bridge-notice] appId=${appId} display=unconfirmed timeout=${result.timeoutMs}`,
      LogPrefix.Steam
    )
  })
  const dialogFrameSent = showDialogBoxModalAuto(steamGame.deps, {
    title,
    message: body,
    type: 'MESSAGE',
    ackId
  })
  logInfo(
    `[bridge-notice] appId=${steamGame.appId} dispatched=in-app-dialog+notify dialog-frame-sent=${dialogFrameSent} display=pending`,
    LogPrefix.Steam
  )
}
