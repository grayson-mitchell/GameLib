/**
 * Engine-dialog and DRM-mode engine preflight helpers lifted out of
 * gameLaunch.ts to keep it under the steam line ceiling (78-05). Imports forward
 * only (gameLaunch and gameBridgeLaunch import from here).
 */
import i18next from 'i18next'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { notify, showDialogBoxModalAuto } from 'backend/dialog/dialog'
import { sendGameStatusUpdate } from 'backend/utils'
import type { CrossoverPreflight } from 'backend/enginewine/decision'
import type { EngineSelection } from 'common/types/engine'
import type { SteamGameHandle } from './router/steamGameHandle'
import { pinnedEngineReader } from './engine/pinnedEngine'

/**
 * Phase 59: notify plus an in-app dialog, copied from
 * maybeNotifyDrmModeFailed's surface. Never marks the bridge failed and
 * never sends steamBridgeSetupRequired (no path reroutes to bottled Steam).
 * title and body are plain text (an OS notification and a MESSAGE frame), so
 * callers render values with `interpolation: { escapeValue: false }`; only an
 * ERROR frame stays escaped, as MessageBoxModal decodes it (quick 261204-bjt).
 */
export function showEngineDialog(
  steamGame: SteamGameHandle,
  title: string,
  body: string,
  tag: string
): void {
  notify(steamGame.deps, { title, body })
  steamGame.deps.appState.raiseMainWindow()
  const ackId = steamGame.deps.dialogs.displayAcks.newId()
  const appId = steamGame.appId
  steamGame.deps.dialogs.displayAcks.track(ackId, (result) => {
    logInfo(
      result.confirmed
        ? `[engine-notice] appId=${appId} tag=${tag} display=confirmed elapsedMs=${result.elapsedMs}`
        : `[engine-notice] appId=${appId} tag=${tag} display=unconfirmed timeout=${result.timeoutMs}`,
      LogPrefix.Steam
    )
  })
  const sent = showDialogBoxModalAuto(steamGame.deps, {
    title,
    message: body,
    type: 'MESSAGE',
    ackId
  })
  logInfo(
    `[engine-notice] appId=${steamGame.appId} tag=${tag} dispatched=in-app-dialog+notify dialog-frame-sent=${sent} display=pending`,
    LogPrefix.Steam
  )
}

/**
 * The notice text for a bridge launch that exited before any game process
 * appeared (261206-cqj). Pure and plain text (OS notification plus MESSAGE
 * frame), per quick 261204-bjt; the title is the launch deadline's own.
 */
export function exitedBeforeStartText(title: string): {
  title: string
  body: string
} {
  return {
    title: i18next.t(
      'gamelib:steam.engine.didntStart.title',
      "Game didn't start"
    ),
    body: i18next.t(
      'gamelib:steam.engine.exitedBeforeStart',
      '{{title}} exited before it started. Check the launch log (Settings > Logs).',
      { title, interpolation: { escapeValue: false } }
    )
  }
}

/** Shows the exited-before-start notice, copying the launch deadline's surface (`onBridgeLaunchDeadline`). */
export function notifyExitedBeforeStart(steamGame: SteamGameHandle): void {
  const text = exitedBeforeStartText(steamGame.getGameInfo().title)
  showEngineDialog(steamGame, text.title, text.body, 'exited-before-start')
}

/**
 * Phase 76 (audit S9, D-02/D-04): the TCP path's offline up-front refusal for a
 * DRM-mode launch. DRM mode is CrossOver-only, so the override is hard-coded to
 * 'crossover' (the per-game override is ineffective here). Runs before
 * preflightCrossover; only refuses, never selects or switches anything.
 */
export async function drmOfflinePrecheck(
  steamGame: SteamGameHandle,
  bottleName: string,
  connectivity: { offline: boolean }
): Promise<{ ok: true } | { ok: false }> {
  if (!connectivity.offline) return { ok: true }
  const twin = await import('backend/enginewine/twin')
  const { isCrossoverMissing } = await import('backend/enginewine/decision')
  const { steamEngineFacts } = await import('./engine/steamEngineDeps')
  const fallback = pinnedEngineReader(steamGame.deps.paths)
  const { isPinnedEngineInstalled } = fallback
  const switchCtx = { paths: steamGame.deps.paths, fallback }
  const { ENGINE_PINS } = twin
  const { offlineLaunchCertainlyBlocked } =
    await import('./engine/offlineRefusal')
  const refusal = offlineLaunchCertainlyBlocked({
    offline: connectivity.offline,
    override: 'crossover',
    // An error in the lookup is "unknown", which never refuses (G25), so only `true` counts.
    crossoverMissing:
      (await isCrossoverMissing(steamGame.deps, {
        hintWineBins: steamEngineFacts(steamGame.deps, steamGame.appId)
          .hintWineBins
      })) === true,
    markerKind: twin.readBottleEngineMarkerKind(switchCtx, bottleName),
    currentPinInstalled: isPinnedEngineInstalled(ENGINE_PINS.current),
    restoreNeedsAbsentPin: twin.restoreNeedsAbsentPin(switchCtx, bottleName)
  })
  if (!refusal.blocked) return { ok: true }
  const why =
    refusal.arm === 'crossover-missing'
      ? `offline, CrossOver is missing and the built-in engine ${ENGINE_PINS.current.id} is not installed`
      : 'offline, and returning this bottle to CrossOver needs an engine pin that is not on disk'
  logWarning(
    `SteamGame: appId ${steamGame.appId} launch blocked before pre-flight: ${why} (${refusal.arm})`,
    LogPrefix.Steam
  )
  showEngineDialog(
    steamGame,
    steamGame.getGameInfo().title,
    i18next.t(
      'gamelib:steam.engine.downloadFailed',
      "GameLib couldn't download its built-in engine ({{reason}}). Check your connection and try again.",
      { reason: 'offline', interpolation: { escapeValue: false } }
    ),
    'engine-download-failed'
  )
  return { ok: false }
}

/**
 * The dialog text and tag for a refused DRM-mode switch back to CrossOver. Pure, so its
 * plain-text rendering (`escapeValue: false`, quick 261204-bjt) is tested without mocks.
 */
export function drmSwitchRefusalText(
  reason: string,
  title: string
): { body: string; tag: string } {
  let body: string
  let tag: string
  if (reason === 'dxvk-failed') {
    body = i18next.t(
      'gamelib:steam.engine.restoreFailed',
      "GameLib couldn't finish switching {{title}} back to CrossOver, so it did not start. Check your connection and try again; GameLib retries the switch on the next launch.",
      { title, interpolation: { escapeValue: false } }
    )
    tag = 'engine-restore-failed'
  } else if (reason === 'shared-bottle' || reason === 'bottle-busy') {
    body = i18next.t(
      'gamelib:steam.engine.sharedBottle',
      "{{title}} is installed in GameLib's shared bridge bottle, where changing engines could stop other games. It can only run there on CrossOver. Uninstall and reinstall it to give it its own bottle.",
      { title, interpolation: { escapeValue: false } }
    )
    tag = 'engine-shared-bottle'
  } else if (reason === 'marker-newer') {
    body = i18next.t(
      'gamelib:steam.engine.markerNewer',
      "{{title}}'s game files were last set up by a newer version of GameLib, so this version won't change its engine. Launch it with the engine it already uses, or update GameLib.",
      { title, interpolation: { escapeValue: false } }
    )
    tag = 'engine-marker-newer'
  } else {
    body = i18next.t(
      'gamelib:steam.engine.drmSwitchRefused',
      "{{title}} could not start in Steam DRM mode because GameLib couldn't switch its game files back to CrossOver ({{reason}}). Close any game running from this bottle and try again.",
      { title, reason, interpolation: { escapeValue: false } }
    )
    tag = 'engine-drm-switch-refused'
  }
  return { body, tag }
}

/**
 * Phase 76 (audit S9, D-01/D-03/D-05/D-06): after a healthy pre-flight, return the
 * bottle to CrossOver through the marker-based switch before a DRM-mode launch.
 * No decideLaunchEngine, no registry selection, no custom ledger (the switch's own
 * busy/game-running refusals are the guard). Silent on success; every refusal shows
 * one dialog and the caller sends the terminal done.
 */
export async function prepareDrmBottleForCrossover(
  steamGame: SteamGameHandle,
  bottleName: string,
  pre: Extract<CrossoverPreflight, { kind: 'healthy' }>
): Promise<{ ok: true } | { ok: false }> {
  const { steamPrepareFacts } = await import('./engine/steamEngineDeps')
  const { prepareBottle } = await import('./engine/prepareBottle')
  const next: EngineSelection = {
    kind: 'crossover',
    reason: 'cx-healthy',
    crossoverBuild: pre.build,
    binDir: pre.binDir
  }
  const prep = await prepareBottle(
    {
      paths: steamGame.deps.paths,
      requestRustInvoke: steamGame.deps.requestRustInvoke
    },
    {
      key: steamGame.appId,
      bottleName,
      next,
      ...steamPrepareFacts(steamGame.deps, steamGame.appId, next),
      ensurePinEngine: steamGame.restorePinEngine,
      onSwitching: () =>
        sendGameStatusUpdate(steamGame.deps, {
          appName: steamGame.appId,
          runner: 'steam',
          status: 'engine-download',
          context: 'setting-up'
        })
    }
  )
  if (prep.ok) return { ok: true }
  logWarning(
    `SteamGame: appId ${steamGame.appId} DRM launch cannot switch the bottle back to CrossOver (${prep.reason}: ${prep.detail}); not launching`,
    LogPrefix.Steam
  )
  const title = steamGame.getGameInfo().title
  const { body, tag } = drmSwitchRefusalText(prep.reason, title)
  showEngineDialog(steamGame, title, body, tag)
  return { ok: false }
}
