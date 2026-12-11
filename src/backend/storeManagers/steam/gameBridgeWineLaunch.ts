/**
 * The 97 head of a bridged Play's launch (96.2-16, D-06, 96.2 plan-time decision Q1): `fireBridgeWineLaunch` prepares
 * what only the TypeScript still decides (the per-game env, the known fixes and the DLL overrides, the DRM environment and
 * its registry writes, the overlay merges, the command parts, the start folder and the wine log), hands all of it as data
 * to the one `steambridge_launch` call, and answers its `started`. Everything from the settle cancel to the wine spawn, and
 * everything after it (the deadline, the helper, the shared redists, the ledger, the launch record, the monitor and its
 * exit reactions), is Rust's. The arms' own reactions (the DRM trace re-log, the overlay notices, the direct-launch
 * report) are `bridge/bridgeSessionReactions.ts`, registered here before the op.
 *
 * Free function taking `steamGame`; references the class only via `import type`. Phase 97 deletes this file when the head
 * ports.
 */
import { dirname } from 'node:path'
import { GameSettings } from 'common/types'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { markBridgeFailedThisSession } from './gameSessionState'
import { getBridgeBottleSettings } from './bridgeBottle'
import { bridgeBottleFacts } from './bridgeBottleLifecycle'
import { dropEngineSelection } from './engine/engineSync'
// Phase 60: Steam overlay in bridged games (macOS).
import {
  appendCxEnvTokens,
  mergeOverlayEnvVars,
  type OverlayLaunchPayload
} from './bridge/overlay/overlayLaunch'
import { openOverlayWineLog } from './bridge/overlay/overlayWineLog'
import { buildOverlayPaths } from './bridge/overlay/overlayPaths'
import {
  formatDirectLaunchStartedLine,
  pushDirectLaunchNotice
} from './bridge/bridgeDirectLaunchOutcome'
import { drmStepError } from './bridge/drm/steamclientLayerMode'
import { resolveBridgeLaunchWorkingDir } from './bridge/launchTarget'
import {
  DRM_DLLPATH_CHANNEL,
  DRM_DLLOVERRIDES_CHANNEL,
  DRM_REGISTRY_TIMEOUT_MS,
  buildDrmLaunchEnvironment,
  drmWineLogPathFor,
  drmWineDebugFromEnv,
  type DrmWineLaunch
} from './gameDrmLaunch'
import type { SteamGameHandle } from './router/steamGameHandle'
import { steambridgeLaunch } from './session/bridgeShims'
import { parseLaunchReply } from './session/bridgeReplies'
import { resolveBridgeGameInstallRoot } from './bridgeInstallState'
import { readBridgeVerdict } from './bridge/bridgeVerdict'
import {
  buildBridgeLaunchOpInput,
  type BridgeLaunchOpParts
} from './bridge/bridgeLaunchOp'
import {
  bindBridgeSessionGeneration,
  expectBridgeSessionReactions,
  type BridgeSessionArms
} from './bridge/bridgeSessionReactions'
import {
  maybeNotifyBridgeLimited,
  maybeNotifyDrmModeFailed
} from './bridge/bridgeLaunchNotices'
import { notifyOverlaySetupFailed } from './bridge/overlay/launchOverlay'

/** The helper-side parts a bridge launch hands the op: only a launch that has a helper has them. */
export type BridgeLaunchHelperHead = NonNullable<BridgeLaunchOpParts['helper']>

/**
 * The bridge bottle settings are the GLOBAL settings plus the bottle fields, so the
 * game's own per-game env (Settings > Advanced > Environment variables, e.g.
 * `CX_ENV`) never reached a bridge launch. Folds it in: a per-game key replaces a
 * same-named (case-insensitive) base entry; every other base entry stays. Runs
 * before the known fixes and the overlay merge so both see the user's values
 * (appendCxEnvTokens keeps an existing CX_ENV first).
 */
export function withUserGameEnv(
  base: GameSettings,
  userEnv: readonly { key: string; value: string }[] | undefined
): GameSettings {
  if (!userEnv?.length) return base
  const userKeys = new Set(userEnv.map((e) => e.key.toUpperCase()))
  return {
    ...base,
    enviromentOptions: [
      ...(base.enviromentOptions ?? []).filter(
        (e) => !userKeys.has(e.key.toUpperCase())
      ),
      ...userEnv
    ]
  }
}

async function readUserGameEnv(
  steamGame: SteamGameHandle
): Promise<GameSettings['enviromentOptions'] | undefined> {
  try {
    const gameConfig = steamGame.deps.gameConfigs.get(steamGame.appId)
    const settings = gameConfig.config || (await gameConfig.getSettings())
    return settings.enviromentOptions
  } catch (error) {
    logWarning(
      `SteamGame: could not read per-game env for appId ${steamGame.appId}: ${String(error)}`,
      LogPrefix.Steam
    )
    return undefined
  }
}

/**
 * Prepares one launch (any arm) and sends it to the Rust op. Resolves whether the game's wine process was started: the
 * op's `started`, `false` for a refusal (the op sent its own notices), for a head step that refused before the op (the DRM
 * notice) and for an unreadable or rejected answer. `opts.helper` is the bridge route's helper data (`null` for a launch
 * with no helper: no-steam-api, withheld, DRM and without-Steam), and `opts.offline` the Play's connectivity reading.
 */
export async function fireBridgeWineLaunch(
  steamGame: SteamGameHandle,
  exePath: string,
  bridgeBottleSettingsIn: GameSettings,
  drm?: DrmWineLaunch,
  overlay?: OverlayLaunchPayload,
  opts?: {
    withoutSteam?: { args: string[]; onNeedsSteam?: () => void }
    helper?: BridgeLaunchHelperHead
    /** The Play's own connectivity reading (G25): the op's helper ensure takes it as it is. */
    offline?: boolean
  }
): Promise<boolean> {
  const reportLaunchFailure = async (error: unknown): Promise<void> => {
    logWarning(
      [`SteamGame: bridge launch failed for appId ${steamGame.appId}`, error],
      LogPrefix.Steam
    )
    if (opts?.withoutSteam) {
      // A direct-launch failure must not poison the bridge route for this session.
      void pushDirectLaunchNotice(steamGame, 'direct-launch-failed')
      return
    }
    if (drm) {
      // D-13: no session mark, no steamBridgeSetupRequired.
      maybeNotifyDrmModeFailed(
        steamGame,
        'bottle-stage',
        drmStepError('bottle-stage', 'wine launch failed: ' + String(error))
          .cause
      )
      return
    }
    await markBridgeFailedThisSession(steamGame.deps, steamGame.appId)
    steamGame.deps.sendFrontendMessage('steamBridgeSetupRequired', {
      appName: steamGame.appId,
      reason: 'bridge-launch-failed',
      fallbackAvailable: true
    })
  }

  const bridgeBottleSettings = withUserGameEnv(
    bridgeBottleSettingsIn,
    await readUserGameEnv(steamGame)
  )

  // Phase 60: true only where overlay tokens were actually applied to this launch. It tells the op the overlay arm and
  // the reactions their attach watch and abnormal-exit notice.
  let overlayInjected = false

  try {
    const { runWineCommand } = steamGame.deps.commandRunner
    const { applySteamBridgeKnownFixes, steamBridgeLaunchCommandParts } =
      await import('./bridgeKnownFixes')
    const { applyBridgeBottleDllOverrides } =
      await import('./bridge/bottleDllOverrides')

    // The install root decides whether the op arms a launch deadline and starts a process monitor at all.
    const installRoot = resolveBridgeGameInstallRoot(
      steamGame,
      exePath,
      bridgeBottleSettings.wineCrossoverBottle
    )
    if (!installRoot) {
      logWarning(
        `SteamGame: launchBridgeGame could not resolve an install root for appId ${steamGame.appId} — no process monitor started, helper will outlive the game until app quit`,
        LogPrefix.Steam
      )
    }

    // quick 261024-tny: the known-fixes hook for the bridge path. It runs on every launch (D2: verbs re-run, no ledger).
    // The applier never rejects by contract; the .catch is belt-and-braces so a fix problem can never reach the outer
    // catch, whose reportLaunchFailure would mark the bridge failed for the session. The gate's early settle cancel
    // (G26) ran before this head, so a pending exit settle cannot reap the verbs it starts.
    const fixedSettings = await applySteamBridgeKnownFixes(
      steamGame.deps,
      steamGame.appId,
      bridgeBottleSettings,
      installRoot,
      // quick 261028-k7l: exePath feeds the generic GameMaker D3D11 runner default.
      exePath
    ).catch((error: unknown) => {
      logWarning(
        `SteamGame: known-fixes application failed for appId ${steamGame.appId}: ${String(error)}`,
        LogPrefix.Steam
      )
      return bridgeBottleSettings
    })

    // 53-19 (D-53-06): measured per-title DLL override in this appId's own bridge bottle (Overlooting nvapi64). Never
    // rejects; .catch is belt-and-braces for the same reason as above.
    let launchSettings = await applyBridgeBottleDllOverrides(
      steamGame.deps,
      steamGame.appId,
      fixedSettings
    ).catch((error: unknown) => {
      logWarning(
        `SteamGame: DLL override application failed for appId ${steamGame.appId}: ${String(error)}`,
        LogPrefix.Steam
      )
      return fixedSettings
    })

    let drmCommandPrefix: string[] = []
    if (drm) {
      const { ready } = drm
      // One runner per bottle (D-11): a known fix must not swap it back.
      if (
        launchSettings.wineVersion.bin !== ready.bottleSettings.wineVersion.bin
      ) {
        logWarning(
          `SteamGame: a launch step changed the wine runner for appId ${steamGame.appId}; restoring the DRM clone runner (D-11)`,
          LogPrefix.Steam
        )
        launchSettings = {
          ...launchSettings,
          wineVersion: ready.bottleSettings.wineVersion,
          winePrefix: ready.bottleSettings.winePrefix
        }
      }
      const env = (drm.buildEnv ?? buildDrmLaunchEnvironment)({
        appId: steamGame.appId,
        traceFile: drm.traceFile,
        macSteamClientDir: drm.macSteamClientDir,
        steamDirHost: ready.bottle.steamDirHost,
        windowsDllDir: ready.runner.windowsDllDir,
        unixDllDir: ready.runner.unixDllDir,
        launchForm: ready.launchForm,
        dllPathChannel: DRM_DLLPATH_CHANNEL,
        dllOverridesChannel: DRM_DLLOVERRIDES_CHANNEL,
        base: launchSettings.enviromentOptions ?? [],
        ...(drm.overlayTokens ? { overlayTokens: drm.overlayTokens } : {})
      })
      if (env.status === 'error') {
        maybeNotifyDrmModeFailed(
          steamGame,
          'bottle-stage',
          drmStepError('bottle-stage', env.cause).cause
        )
        return false
      }
      launchSettings = {
        ...launchSettings,
        enviromentOptions: env.enviromentOptions
      }
      // Dev-only diagnostic channel list (56-20); validated, DRM launches only.
      const wineDebug = drmWineDebugFromEnv(process.env.GAMELIB_DRM_WINEDEBUG)
      if (wineDebug) {
        launchSettings = {
          ...launchSettings,
          enviromentOptions: [
            ...(launchSettings.enviromentOptions ?? []),
            { key: 'WINEDEBUG', value: wineDebug }
          ]
        }
        logInfo(
          `SteamGame: drm launch appId ${steamGame.appId}: WINEDEBUG=${wineDebug} (GAMELIB_DRM_WINEDEBUG)`,
          LogPrefix.Steam
        )
      }
      drmCommandPrefix = env.commandPrefix
      if (drm.overlayTokens?.length) overlayInjected = true

      for (const cmd of env.registryCommands) {
        let timer: ReturnType<typeof setTimeout> | undefined
        const timeout = new Promise<'timeout'>((resolveTimeout) => {
          timer = setTimeout(
            () => resolveTimeout('timeout'),
            DRM_REGISTRY_TIMEOUT_MS
          )
          timer.unref?.()
        })
        let failure: string | undefined
        try {
          const res = await Promise.race([
            runWineCommand({
              gameSettings: launchSettings,
              commandParts: [...cmd],
              wait: true,
              protonVerb: 'run',
              skipPrefixCheckIKnowWhatImDoing: true
            }),
            timeout
          ])
          if (res === 'timeout') {
            failure = `timed out after ${DRM_REGISTRY_TIMEOUT_MS} ms`
          } else if (res.code !== 0) {
            // log-secret-gate-exempt: reg.exe stderr is wine's own diagnostic text, no credential.
            failure = `code=${String(res.code)}, stderr=${String(res.stderr ?? '').slice(0, 200)}`
          }
        } catch (error) {
          failure = String(error)
        } finally {
          if (timer) clearTimeout(timer)
        }
        if (failure !== undefined) {
          maybeNotifyDrmModeFailed(
            steamGame,
            'bottle-stage',
            drmStepError(
              'bottle-stage',
              `DLL override registry write failed: ${failure}`
            ).cause
          )
          return false
        }
      }
    }

    if (!drm && overlay?.kind === 'env') {
      // Fallback engine (D-07): its own runner stands; no restore.
      try {
        launchSettings = {
          ...launchSettings,
          enviromentOptions: mergeOverlayEnvVars(
            launchSettings.enviromentOptions ?? [],
            overlay.vars
          )
        }
        overlayInjected = true
      } catch (error) {
        await notifyOverlaySetupFailed(steamGame, 'env', String(error))
      }
    } else if (!drm && overlay?.kind === 'cx-env') {
      // One runner per bottle (T-60-08-04): a known fix must not swap it.
      if (launchSettings.wineVersion.bin !== overlay.runnerBin) {
        logWarning(
          `SteamGame: a launch step changed the wine runner for appId ${steamGame.appId}; restoring the overlay clone runner`,
          LogPrefix.Steam
        )
        launchSettings = {
          ...launchSettings,
          wineVersion: getBridgeBottleSettings(steamGame.deps, steamGame.appId)
            .wineVersion
        }
      }
      const merged = appendCxEnvTokens(
        launchSettings.enviromentOptions ?? [],
        overlay.tokens
      )
      if (merged.status === 'ok') {
        launchSettings = { ...launchSettings, enviromentOptions: merged.env }
        overlayInjected = true
      } else {
        await notifyOverlaySetupFailed(steamGame, 'env', merged.cause)
      }
    }

    if (drm) {
      logInfo(drm.anchorLine, LogPrefix.Steam)
      logInfo(
        `SteamGame: launching appId ${steamGame.appId} in steamclient-layer DRM mode (helper=${drm.ready.bottle.helperWinPath}, crossover=${drm.ready.anchor.crossover}, client=${drm.ready.anchor.client}, form=${drm.ready.launchForm})`,
        LogPrefix.Steam
      )
    }
    // The DRM launch is the declared real-profile arm of the two-profile
    // rule (gamelib-conventions): it needs the user's real CrossOver bottle
    // and Mac Steam's steamclient.dylib under the real HOME, so it inherits
    // process.env and no HOME/XDG entry is assigned.
    // Real Steam starts the game in the install root (or the launch entry's
    // workingdir), not the exe's own dir: Grim Dawn (x64/Grim Dawn.exe)
    // finds database/ and Resources/ relative to its cwd. The helper's
    // CreateProcessW passes a NULL lpCurrentDirectory, so the game inherits
    // this cwd as its Windows current directory.
    const launchCwd =
      resolveBridgeLaunchWorkingDir(steamGame.deps, steamGame.appId) ??
      installRoot ??
      dirname(exePath)

    // The wine log's path is the head's; the op opens it (bounded, symlink-safe) and appends the wine output. DRM keeps
    // its one next to the trace (D-15). A TCP overlay launch gets its own: `openOverlayWineLog` makes the file (with its
    // retention of the app's older logs) and hands its path over, and the op appends to it.
    let wineLogPath: string | null = null
    if (drm) {
      wineLogPath = drmWineLogPathFor(drm.traceFile)
      logInfo(
        `SteamGame: drm launch appId ${steamGame.appId}: wine log ${wineLogPath}`,
        LogPrefix.Steam
      )
    } else if (overlayInjected) {
      const overlayWineLog = openOverlayWineLog(
        buildOverlayPaths(steamGame.deps.paths.appFolder)?.traceRoot ?? '',
        steamGame.appId,
        Date.now()
      )
      if (overlayWineLog) {
        wineLogPath = overlayWineLog.path
        overlayWineLog.close()
        logInfo(
          `SteamGame: overlay launch appId ${steamGame.appId}: wine log ${wineLogPath}`,
          LogPrefix.Steam
        )
      }
    }

    const commandParts = drm
      ? [...drmCommandPrefix, drm.ready.bottle.helperWinPath, drm.gameWinPath]
      : steamBridgeLaunchCommandParts(
          steamGame.deps,
          steamGame.appId,
          exePath,
          installRoot
        )

    const payload = buildBridgeLaunchOpInput({
      appId: steamGame.appId,
      offline: opts?.offline === true,
      title: steamGame.getGameInfo().title || steamGame.appId,
      exePath,
      installRoot,
      helper: opts?.helper ?? null,
      settings: launchSettings,
      redistSettings: bridgeBottleSettings,
      commandParts,
      startFolder: launchCwd,
      facts: bridgeBottleFacts(steamGame.deps, steamGame.appId),
      ...(opts?.withoutSteam ? { withoutSteam: opts.withoutSteam } : {}),
      ...(drm ? { drm: true } : {}),
      ...(overlayInjected ? { overlay: { shimLines: [] } } : {}),
      wineLogPath
    })

    // 96.2-14: the arms' reactions are registered before the op, so no event of the new session arrives unregistered.
    const arms: BridgeSessionArms = {
      ...(drm ? { drm: { traceFile: drm.traceFile } } : {}),
      ...(overlayInjected ? { overlay: true } : {}),
      ...(opts?.withoutSteam ? { withoutSteam: true } : {}),
      launchStartedAt: Date.now()
    }
    if (drm || overlayInjected || opts?.withoutSteam) {
      expectBridgeSessionReactions(steamGame, arms)
    }

    const reply = await steambridgeLaunch(steamGame.deps, payload).then(
      parseLaunchReply,
      parseLaunchReply
    )
    if (!reply.started) return false

    // The game is started: Rust's session is live. What follows is bookkeeping (the generation binding, the limited-
    // functionality notice, the log line), and a throw in it must never read as a failed launch: the catch below drops
    // the engine selection and offers the bottled-Steam fallback over a running game (96.2 WR-06).
    try {
      bindBridgeSessionGeneration(steamGame, reply.generation)

      // D-51-02/D-51-04: the helper is ready or has fallen back to identity-only, so the game IS running; this is where
      // any limited functionality is logged and notified. It ran just before the spawn in the TS (the recorded delta of
      // Q1). Re-reads the verdict fresh so the placement's own write is reflected.
      if (reply.helper !== null) {
        maybeNotifyBridgeLimited(
          steamGame,
          readBridgeVerdict(steamGame.deps, steamGame.appId),
          reply.helper === 'fallback-identity'
        )
      }

      if (opts?.withoutSteam) {
        logInfo(
          formatDirectLaunchStartedLine(steamGame.appId, 'bridge', exePath),
          LogPrefix.Steam
        )
      }
    } catch (error) {
      logWarning(
        [
          `SteamGame: appId ${steamGame.appId} started, but its post-launch bookkeeping failed`,
          error
        ],
        LogPrefix.Steam
      )
    }
    return true
  } catch (error) {
    // A head step threw before the op began a session (the post-op bookkeeping has its own catch above): only the engine
    // selection the head's own `selectLaunchEngine` registered is left to drop.
    await dropEngineSelection(steamGame.deps, steamGame.appId)
    await reportLaunchFailure(error)
    return false
  }
}
