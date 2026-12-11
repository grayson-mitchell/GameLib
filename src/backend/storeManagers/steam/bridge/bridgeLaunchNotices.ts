/**
 * The bridge launch notices and the TCP bridge engine choice (H6, 90.2-16), moved unchanged out of `gameLaunch.ts`, which
 * 90.2 deletes (D-08). `gameLaunch.ts` lifted them out of SteamGame in 62-07 (D-06 mechanical lift: this -> steamGame).
 * Their callers are the bridge launch (`gameBridgeLaunch.ts`, `gameBridgeWineLaunch.ts`), the bridge launch route
 * (`bridgeLaunchRoute.ts`), the DRM mode launch (`drm/drmModeLaunch.ts`) and `games.ts` (`sendLaunchDone`). Phase 96
 * deletes this file when the bridge launch and bottle lifecycle port.
 */
import i18next from 'i18next'
import { GameSettings } from 'common/types'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { notify, showDialogBoxModalAuto } from 'backend/dialog/dialog'
import { sendGameStatusUpdate } from 'backend/utils'
import type { SteamBridgeVerdict } from '../stores'
import { killBridgeBottleWineServer } from '../bridgeBottleLifecycle'
import { getBridgeBottleSettings } from '../bridgeBottle'
import type { CrossoverPreflight } from 'backend/enginewine/decision'
import type { EngineSelection } from 'common/types/engine'
import {
  dropEngineSelection,
  setSteamEngineSelection
} from '../engine/engineSync'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { formatDrmNoticeLine, type DrmStep } from './drm/steamclientLayerMode'
import {
  markBridgeLimitedNoticeShown,
  setBridgeIdentityFallback
} from './bridgeVerdict'
import { engineLabelForLog, drmStepNoticeText } from '../gameDrmLaunch'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { steambridgeHelperStop } from '../session/bridgeShims'
import { parseHelperStopReply } from '../session/bridgeReplies'
import { showEngineDialog } from '../gameEngineDialogs'
import {
  ensureBuiltInEngineForInstall,
  pinnedEngineReader
} from '../engine/pinnedEngine'

/**
 * D-51-02/D-51-04 (Phase 51 Plan 12): the one-time "limited Steam
 * features" notice plus the every-launch `[bridge-notice]` log line.
 * Called from `launchBridgeGame()` once the helper has reported ready or
 * fallback-identity, and before `runWineCommand` fires -- never for the
 * no-steam-api branch, which spawns no helper and has nothing to stub.
 *
 * `setBridgeIdentityFallback` is persisted on EVERY call (true or false)
 * so a game that regains real-AppID init after a prior fallback clears
 * the stale flag -- the log line and `notify()` only fire when there is
 * something limited to report (stubbed interfaces or an identity
 * fallback); a clean verdict with no fallback logs nothing and never
 * calls `notify()`. `notify()` itself is gated separately, by
 * `verdict.limitedNoticeShown` (D-51-02: shown once per game, logged
 * every time) -- `markBridgeLimitedNoticeShown` persists that flag the
 * first time it fires.
 */
export function maybeNotifyBridgeLimited(
  steamGame: SteamGameHandle,
  verdict: SteamBridgeVerdict | undefined,
  identityFallback: boolean
): void {
  setBridgeIdentityFallback(steamGame.deps, steamGame.appId, identityFallback)

  const stubbedInterfaces = verdict?.scan?.stubbedInterfaces ?? []
  const isLimited = identityFallback || stubbedInterfaces.length > 0
  if (!isLimited) {
    return
  }

  const reason = identityFallback
    ? 'identity-fallback'
    : `stubbed:${stubbedInterfaces.join(',')}`
  logInfo(
    `[bridge-notice] appId=${steamGame.appId} reason=${reason}`,
    LogPrefix.Steam
  )

  if (verdict?.limitedNoticeShown === true) {
    return
  }

  const bodyParts = [
    i18next.t(
      'gamelib:steam.bridge.limited.body',
      'Achievements and cloud saves do not sync for this game via the bridge.'
    )
  ]
  if (identityFallback) {
    bodyParts.push(
      i18next.t(
        'gamelib:steam.bridge.limited.identityFallback',
        'Steam would not run this game under its own ID, so it runs with your Steam identity only.'
      )
    )
  }

  notify(steamGame.deps, {
    title: i18next.t(
      'gamelib:steam.bridge.limited.title',
      'Some Steam features are limited'
    ),
    body: bodyParts.join(' ')
  })
  markBridgeLimitedNoticeShown(steamGame.deps, steamGame.appId)
}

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

/** Terminal 'done' status for a launch that will not start (idempotent). */
export function sendLaunchDone(steamGame: SteamGameHandle): void {
  sendGameStatusUpdate(steamGame.deps, {
    appName: steamGame.appId,
    runner: 'steam',
    status: 'done'
  })
}

/**
 * Phase 59: DRM-mode and bottled-Steam launches are CrossOver-only. Shown on
 * every blocked attempt (the user pressed Play and nothing else will tell
 * them why it did nothing).
 */
export function notifyCrossoverRequired(
  steamGame: SteamGameHandle,
  kind: 'drm' | 'bottled',
  pre: CrossoverPreflight
): void {
  const reason =
    pre.kind === 'expired'
      ? i18next.t(
          'gamelib:steam.engine.reason.cxExpired',
          'CrossOver trial expired'
        )
      : pre.kind === 'broken'
        ? i18next.t(
            'gamelib:steam.engine.reason.cxBroken',
            "CrossOver isn't working"
          )
        : i18next.t(
            'gamelib:steam.engine.reason.cxMissing',
            'CrossOver not found'
          )
  logWarning(
    `SteamGame: appId ${steamGame.appId} ${kind} launch needs CrossOver but pre-flight is ${pre.kind}; not launching (no built-in engine, no fallback)`,
    LogPrefix.Steam
  )
  const body =
    kind === 'drm'
      ? i18next.t(
          'gamelib:steam.engine.crossoverRequired.drm',
          'This game uses Steam DRM support that needs CrossOver ({{reason}}). Install or renew CrossOver, then try again.',
          { reason, interpolation: { escapeValue: false } }
        )
      : i18next.t(
          'gamelib:steam.engine.crossoverRequired.bottled',
          'This game runs through Windows Steam, which needs CrossOver ({{reason}}). Install or renew CrossOver, then try again.',
          { reason, interpolation: { escapeValue: false } }
        )
  showEngineDialog(
    steamGame,
    steamGame.getGameInfo().title,
    body,
    `crossover-required-${kind}`
  )
}

/**
 * Phase 59 (D-05/D-06/D-07/D-09/D-14/D-15): a fresh pre-flight and engine
 * decision for every TCP bridge launch. Downloads the built-in engine on
 * first need, registers the choice, prepares the bottle for it, and
 * re-reads the settings so every later spawn uses the registered engine.
 */
export async function selectLaunchEngine(
  steamGame: SteamGameHandle,
  current: GameSettings,
  connectivity: { offline: boolean }
): Promise<{ ok: true; settings: GameSettings } | { ok: false }> {
  const bottleName = current.wineCrossoverBottle
  const { decideLaunchEngine } = await import('backend/enginewine/decision')
  const { recordLaunchDecision } = await import('backend/enginewine/state')
  const { launchDecisionFrom } = await import('../engine/engineDecisionReply')
  const clearEngineSelection = (key: string) =>
    dropEngineSelection(steamGame.deps, key)
  const { prepareBottle } = await import('../engine/prepareBottle')
  const { STEAM_ENGINE_RUNNER, steamEngineStateFacts } =
    await import('../engine/steamEngineDeps')
  const { isNonCrossover } = await import('backend/enginewine/twin')
  const title = steamGame.getGameInfo().title

  // G22/G25: offline, some launches cannot start on any branch: CrossOver missing needs the
  // current pin downloaded, and a built-in-engine bottle whose restore needs the absent pin
  // cannot restore under a healthy CrossOver (59-26). The probe's result cannot change that,
  // so refuse now instead of waiting it out. The offline reading is a fresh check taken at
  // Play (the monitor status can be stale, 59-40 diagnosis). This only refuses: no engine is
  // selected and nothing is routed or launched, so D-07/D-09 hold, and every launch that can
  // start still probes below.
  const { isCrossoverMissing } = await import('backend/enginewine/decision')
  const {
    steamPrepareFacts,
    steamEngineFacts,
    steamWineBinHints,
    readSteamEngineOverride
  } = await import('../engine/steamEngineDeps')
  const { parseEngineOverride } = await import('backend/enginewine/twin')
  const earlyOverride = parseEngineOverride(
    readSteamEngineOverride(steamGame.deps, steamGame.appId)
  )
  if (
    connectivity.offline &&
    (earlyOverride === 'automatic' || earlyOverride === 'crossover')
  ) {
    const twin = await import('backend/enginewine/twin')
    const fallback = pinnedEngineReader(steamGame.deps.paths)
    const { isPinnedEngineInstalled } = fallback
    const switchCtx = { paths: steamGame.deps.paths, fallback }
    const { ENGINE_PINS } = twin
    const { offlineLaunchCertainlyBlocked } =
      await import('../engine/offlineRefusal')
    const refusal = offlineLaunchCertainlyBlocked({
      offline: connectivity.offline,
      override: earlyOverride,
      // An error in the lookup is "unknown", which never refuses (G25), so only `true` counts.
      crossoverMissing:
        (await isCrossoverMissing(steamGame.deps, {
          hintWineBins: steamWineBinHints(steamGame.deps)
        })) === true,
      markerKind: twin.readBottleEngineMarkerKind(switchCtx, bottleName),
      currentPinInstalled: isPinnedEngineInstalled(ENGINE_PINS.current),
      restoreNeedsAbsentPin: twin.restoreNeedsAbsentPin(switchCtx, bottleName)
    })
    if (refusal.blocked) {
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
        title,
        i18next.t(
          'gamelib:steam.engine.downloadFailed',
          "GameLib couldn't download its built-in engine ({{reason}}). Check your connection and try again.",
          { reason: 'offline', interpolation: { escapeValue: false } }
        ),
        'engine-download-failed'
      )
      return { ok: false }
    }
  }

  // 87-54: the decision is Rust's; the stored override, the monitor's phase and the wine-binary hints go as values.
  const decision = launchDecisionFrom(
    await decideLaunchEngine(steamGame.deps, {
      key: steamGame.appId,
      bottleName,
      ...(await steamEngineFacts(steamGame.deps, steamGame.appId))
    })
  )
  if (decision.kind === 'unavailable') {
    logWarning(
      `SteamGame: appId ${steamGame.appId} engine override ${decision.override} is unavailable: ${decision.detail}`,
      LogPrefix.Steam
    )
    showEngineDialog(
      steamGame,
      title,
      i18next.t(
        'gamelib:steam.engine.overrideUnavailable',
        'The engine chosen for this game in Wine settings is not available ({{detail}}). Choose Automatic or install it.',
        { detail: decision.detail, interpolation: { escapeValue: false } }
      ),
      'override-unavailable'
    )
    return { ok: false }
  }

  if (decision.needsDownload && decision.pin) {
    const engine = await ensureBuiltInEngineForInstall(steamGame, decision.pin)
    if ('status' in engine && engine.status === 'abort') {
      return { ok: false }
    }
    if ('status' in engine) {
      showEngineDialog(
        steamGame,
        title,
        engine.error ?? '',
        'engine-download-failed'
      )
      return { ok: false }
    }
  }

  const sel: EngineSelection = decision.selection
  if (!setSteamEngineSelection(steamGame.appId, sel)) {
    logWarning(
      `SteamGame: appId ${steamGame.appId} engine selection was rejected (${engineLabelForLog(sel)}); not launching`,
      LogPrefix.Steam
    )
    showEngineDialog(
      steamGame,
      title,
      i18next.t(
        'gamelib:steam.engine.selectionRejected',
        "GameLib couldn't set up {{engine}} for this game, so it did not start. Check the launch log (Settings > Logs).",
        {
          engine: sel.kind === 'crossover' ? 'CrossOver' : sel.label,
          interpolation: { escapeValue: false }
        }
      ),
      'engine-selection-rejected'
    )
    return { ok: false }
  }
  const prep = await prepareBottle(
    {
      paths: steamGame.deps.paths,
      requestRustInvoke: steamGame.deps.requestRustInvoke
    },
    {
      key: steamGame.appId,
      bottleName,
      next: sel,
      // 59-UAT G10: an override to CrossOver on an expired bottle must not run
      // the DXVK restore through CrossOver.
      crossoverHealthy: decision.preflight?.kind === 'healthy',
      ...(await steamPrepareFacts(steamGame.deps, steamGame.appId, sel)),
      // WR-05: a restore's pin download reports the same progress as a launch download.
      ensurePinEngine: steamGame.restorePinEngine,
      // IN-05 (59-22): a real engine switch is "setting up", not a stale
      // "Downloading (100%)", until the monitor's launching status.
      onSwitching: () =>
        sendGameStatusUpdate(steamGame.deps, {
          appName: steamGame.appId,
          runner: 'steam',
          status: 'engine-download',
          context: 'setting-up'
        })
    }
  )
  if (!prep.ok) {
    if (prep.reason === 'dxvk-failed' && sel.kind === 'crossover') {
      // CR-03 (D-03/D-07): never start on CrossOver over DXVK-macOS DLLs. No reroute to
      // bottled Steam; the switch is retried on the next launch.
      await clearEngineSelection(steamGame.appId)
      logWarning(
        `SteamGame: appId ${steamGame.appId} could not switch back to CrossOver (${prep.detail}); not launching`,
        LogPrefix.Steam
      )
      showEngineDialog(
        steamGame,
        title,
        i18next.t(
          'gamelib:steam.engine.restoreFailed',
          "GameLib couldn't finish switching {{title}} back to CrossOver, so it did not start. Check your connection and try again; GameLib retries the switch on the next launch.",
          { title, interpolation: { escapeValue: false } }
        ),
        'engine-restore-failed'
      )
      return { ok: false }
    }
    if (prep.reason === 'dxvk-failed') {
      // The built-in engine is best-effort: missing DXVK degrades Direct3D
      // but is not a launch blocker.
      logWarning(
        `SteamGame: appId ${steamGame.appId} DXVK setup failed (${prep.detail}); continuing`,
        LogPrefix.Steam
      )
    } else if (
      prep.reason === 'shared-bottle' ||
      prep.reason === 'bottle-busy'
    ) {
      // 59-REVIEW WR-06: refuse, kill nothing, and say why.
      await clearEngineSelection(steamGame.appId)
      logWarning(
        `SteamGame: appId ${steamGame.appId} cannot switch engine (${prep.reason}: ${prep.detail}); not launching`,
        LogPrefix.Steam
      )
      showEngineDialog(
        steamGame,
        title,
        i18next.t(
          'gamelib:steam.engine.sharedBottle',
          "{{title}} is installed in GameLib's shared bridge bottle, where changing engines could stop other games. It can only run there on CrossOver. Uninstall and reinstall it to give it its own bottle.",
          { title, interpolation: { escapeValue: false } }
        ),
        'engine-shared-bottle'
      )
      return { ok: false }
    } else if (prep.reason === 'marker-newer') {
      // Quick 261109-w52: the bottle's engine marker is from a newer GameLib build.
      await clearEngineSelection(steamGame.appId)
      logWarning(
        `SteamGame: appId ${steamGame.appId} cannot switch engine (${prep.reason}: ${prep.detail}); not launching`,
        LogPrefix.Steam
      )
      showEngineDialog(
        steamGame,
        title,
        i18next.t(
          'gamelib:steam.engine.markerNewer',
          "{{title}}'s game files were last set up by a newer version of GameLib, so this version won't change its engine. Launch it with the engine it already uses, or update GameLib.",
          { title, interpolation: { escapeValue: false } }
        ),
        'engine-marker-newer'
      )
      return { ok: false }
    } else {
      await clearEngineSelection(steamGame.appId)
      logWarning(
        `SteamGame: appId ${steamGame.appId} cannot switch engine (${prep.reason}: ${prep.detail}); not launching`,
        LogPrefix.Steam
      )
      return { ok: false }
    }
  }

  // Engine and version on every launch (D-14) plus the untested-build line
  // (D-15), written from the decision so they cannot drift from it.
  for (const line of decision.logLines) {
    logInfo(`SteamGame: appId ${steamGame.appId} ${line}`, LogPrefix.Steam)
  }
  // 87-54: the record is Rust's now (it pushes `engineStateChanged` itself); the bridge's facts go as values. A refused
  // record must not stop a launch that is otherwise ready.
  try {
    await recordLaunchDecision(steamGame.deps, {
      runner: STEAM_ENGINE_RUNNER,
      appName: steamGame.appId,
      bottleName,
      override: decision.override,
      selection: decision.selection,
      preflight: decision.preflight,
      facts: steamEngineStateFacts(steamGame.deps, steamGame.appId)
    })
  } catch (error) {
    logWarning(
      `SteamGame: appId ${steamGame.appId} could not record the launch decision: ${String(error)}`,
      LogPrefix.Steam
    )
  }

  if (
    isNonCrossover(sel) &&
    decision.override === 'automatic' &&
    sel.reason !== 'cx-inconclusive'
  ) {
    const body =
      sel.reason === 'cx-expired'
        ? i18next.t(
            'gamelib:steam.engine.toast.cxExpired',
            'CrossOver trial expired — using built-in engine'
          )
        : sel.reason === 'cx-broken'
          ? i18next.t(
              'gamelib:steam.engine.toast.cxBroken',
              "CrossOver isn't working — using built-in engine"
            )
          : i18next.t(
              'gamelib:steam.engine.toast.cxMissing',
              'CrossOver not found — using built-in engine'
            )
    notify(steamGame.deps, { title, body })
  }
  // 59-01 `nag_blocks: no`: a CrossOver trial reminder does not block a
  // launch, so no nag handling exists here. An expired bottle does hang
  // behind CodeWeavers' own dialog; the launch deadline in
  // fireBridgeWineLaunch bounds that. GameLib never edits NagTime, the
  // registry or the licence and never suppresses CodeWeavers' prompts.

  return {
    ok: true,
    settings: getBridgeBottleSettings(steamGame.deps, steamGame.appId)
  }
}

/**
 * Phase 59 (D-10/D-11): the launch deadline fired with no game process
 * seen. Stops the bottle with the running engine's own wineserver (before
 * the registry entry that names it is cleared), stops the helper, and tells
 * the user. No fallback retry, no markBridgeFailedThisSession, no
 * steamBridgeSetupRequired: a game that never appeared on CrossOver is not
 * evidence that the bridge is broken, and retrying on the built-in engine
 * would hide the problem the user needs to see.
 */
export async function onBridgeLaunchDeadline(
  steamGame: SteamGameHandle,
  clearLaunchRecord: () => void,
  armedSelection: EngineSelection | undefined
): Promise<void> {
  const { engineLogLabel } = await import('backend/enginewine/twin')
  const { LAUNCH_DEADLINE_MS } = await import('common/types/engine')
  // Phase 59 UAT (G5): the monitor's onStopped can clear the registry entry
  // before the deadline fires, so fall back to the selection seen at arm time.
  const sel = engineSelectionView.get(steamGame.appId) ?? armedSelection
  logWarning(
    `SteamGame: appId ${steamGame.appId} launch deadline fired (${sel ? engineLogLabel(sel) : 'engine=crossover'}); stopping the bottle`,
    LogPrefix.Steam
  )
  steamGame.deps.steamLaunchRuntime.monitors.stopBottleProcessMonitor(
    steamGame.appId
  )
  await killBridgeBottleWineServer(steamGame.deps, steamGame.appId, 15_000)
  // A rejection reads as a no-op stop with one word logged (96-17), so the deadline path goes on.
  await steambridgeHelperStop(steamGame.deps, {
    appId: steamGame.appId
  }).then(parseHelperStopReply, parseHelperStopReply)
  clearLaunchRecord()
  await dropEngineSelection(steamGame.deps, steamGame.appId)
  sendLaunchDone(steamGame)
  showEngineDialog(
    steamGame,
    i18next.t('gamelib:steam.engine.didntStart.title', "Game didn't start"),
    i18next.t(
      'gamelib:steam.engine.didntStart.body',
      "{{title}} did not start within {{seconds}} seconds, so GameLib stopped it. Check the launch log (Settings > Logs) and this game's known fixes.",
      {
        title: steamGame.getGameInfo().title,
        seconds: LAUNCH_DEADLINE_MS / 1000,
        interpolation: { escapeValue: false }
      }
    ),
    'didnt-start'
  )
}
