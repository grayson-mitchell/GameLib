/**
 * The TypeScript driver of a bridge-bottle install (65-11, D-12 step 4). Renamed from gameInstallBridge.ts by 95.2-14
 * and rewritten over the Rust install op by 95.2-15. Scheduled `deletedBy: 96`.
 *
 * Rust runs the install (`steambridge_install`): the depot download into the bottle's own `steamapps` (D-95.2-D), the
 * shim placement, the verdicts and flips, the dead ends, the shared redists and the DRM mode. This file keeps only what
 * the decisions of 95.2 keep in TS until 96:
 *
 * - the bottle-name guard and the sign-in lease ahead of provisioning (D-95.2-A, 59-UAT G2): a signed-out user stops
 *   before any engine download or bottle creation, and the lease is released in the one `finally`;
 * - bottle provisioning, unchanged (D-02), on the engine settings it chose;
 * - the engine settings for the redist pass (OD-B), computed before the op and sent as `bottleSettings` or, when there
 *   is no usable engine, as `redistSkipped`;
 * - the removal facts for the op's dead ends (OD-C), built by the one `bridgeRemovalFacts`;
 * - the join over a live install of the same app (`runJoinedInstallFlight`, T-23-12);
 * - the DRM tail (D-03): Rust answers `drmPrefetch` and TS only asks the prefetch op (`steambridge_drm_prefetch`) to run the downloads;
 * - the owed finish: `steambridge_install_finish` is called in a `finally` after the tail, so the finish is attempted
 *   even if the tail throws, and Rust sends the one terminal `done` and the one toast.
 *
 * Exactly one `done` and one toast per install. Rust sends them for every path it ran; this file sends one `done` only
 * where Rust provably sent none: an install already cancelled before the op, an op refused before it ran, or a throw from
 * provisioning or the settings. A `steambridge_install:panic` gets none, because Rust's terminal guard sent it.
 *
 * Imports forward only (bridgeInstallState, installFlight); takes a `SteamGameHandle` (90.2-21, D-04) via `import type`.
 * ensureBuiltInEngineForInstall lives in engine/pinnedEngine.ts (moved out in 95.2-12).
 */
import { GameSettings, InstallArgs } from 'common/types'
import { InstallResult } from 'common/types/game_manager'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { sendGameStatusUpdate } from 'backend/utils'
import { knownInstallKey } from 'backend/safety/knownInstalls'
import { markBridgeFailedThisSession } from './gameSessionState'
import * as bottle from './bottle'
import * as bbLifecycle from './bridgeBottleLifecycle'
import * as bridgeBottle from './bridgeBottle'
import { buildFallbackGameSettings } from 'backend/enginewine/twin'
import type { NonCrossoverEngine } from 'common/types/engine'
import { ensureBuiltInEngineForInstall } from './engine/pinnedEngine'
import {
  steambridgeBridgeBottleSettings,
  steambridgeDrmPrefetch,
  steambridgeInstall,
  steambridgeInstallFinish
} from './session/bridgeShims'
import {
  parseBridgeBottleSettingsReply,
  parseBridgeInstallReply,
  parseDrmPrefetchReply,
  parseInstallFinishReply,
  type BridgeInstallReply
} from './session/bridgeReplies'
import { parseInstallReply } from './session/installReplies'
import type { SteamGameHandle } from './router/steamGameHandle'
import {
  installResultForRefusal,
  runJoinedInstallFlight
} from './installFlight'

export async function installBridgeGame(
  steamGame: SteamGameHandle,
  args: InstallArgs
): Promise<InstallResult> {
  // quick/261016-u1w (D-A): a fresh install targets this game's OWN
  // per-game bridge bottle, bridgeBottleNameFor(appId).
  const bridgeBottleName = bridgeBottle.bridgeBottleNameFor(steamGame.appId)
  if (!bridgeBottleName) {
    logWarning(
      `SteamGame: installBridgeGame rejected non-numeric appId ${steamGame.appId} — no per-game bottle name`,
      LogPrefix.Steam
    )
    await markBridgeFailedThisSession(steamGame.deps, steamGame.appId)
    return {
      status: 'error',
      error: `Invalid appId: "${steamGame.appId}"`
    }
  }

  // 59-UAT G2: sign-in is checked FIRST, so a refused session returns before
  // any engine download or bottle creation. Phase 54: the one lease spans
  // provisioning and the Rust install (acquireAuthenticated may be held across
  // long work; only the idle timer after the last release closes the session).
  const lease = await steamGame.deps.steamUser.acquireAuthenticated({
    reason: 'user-install',
    appName: steamGame.appId
  })
  if (!lease.ok) {
    return installResultForRefusal(steamGame, lease.reason)
  }
  try {
    // 59-REVIEW WR-11 / CR-01 (install cancel): the download queue aborts an
    // install by id, so provisioning observes that controller's signal. A
    // live controller is reused; a missing or already-aborted one (IN-03) is
    // replaced. A controller this install created stays registered until the
    // depot run registers its own, so no cancel can land in a gap; the
    // finally removes it only if it is still ours.
    let installEngine: NonCrossoverEngine | 'crossover' | null = null
    let signal: AbortSignal | undefined
    let ownsController = false
    try {
      if (
        !bridgeBottle.isBridgeBottleReady(
          steamGame.deps.paths,
          bridgeBottleName
        )
      ) {
        const reused =
          steamGame.deps.aborts.has(steamGame.appId) &&
          steamGame.deps.aborts.getSignal(steamGame.appId)?.aborted === false
        signal = reused
          ? steamGame.deps.aborts.getSignal(steamGame.appId)
          : steamGame.deps.aborts.create(steamGame.appId).signal
        ownsController = !reused
        const provisioned = await provisionBridgeBottleForInstall(
          steamGame,
          bridgeBottleName,
          signal,
          { forceWindowsViaBottle: args.steamForceWindowsViaBottle === true }
        )
        if ('result' in provisioned) return provisioned.result
        installEngine = provisioned.engine
        if (signal?.aborted) {
          if (provisioned.createdHere) {
            await bbLifecycle.discardNewBridgeBottle(
              steamGame.deps,
              bridgeBottleName
            )
          }
          return sendDoneAndAbort(steamGame)
        }
      }
      return await runBridgeInstallFlight(
        steamGame,
        args,
        bridgeBottleName,
        installEngine,
        signal
      )
    } finally {
      if (
        ownsController &&
        signal &&
        steamGame.deps.aborts.getSignal(steamGame.appId) === signal
      ) {
        steamGame.deps.aborts.delete(steamGame.appId)
      }
    }
  } catch (error) {
    // A throw from provisioning or the settings ended the install before the Rust op ran: Rust sent no `done`.
    sendDone(steamGame)
    throw error
  } finally {
    lease.release()
  }
}

/** The one terminal `done` that settles a tile whose install ended on a path Rust did not run. */
function sendDone(steamGame: SteamGameHandle): void {
  sendGameStatusUpdate(steamGame.deps, {
    appName: steamGame.appId,
    runner: 'steam',
    status: 'done'
  })
}

function sendDoneAndAbort(steamGame: SteamGameHandle): InstallResult {
  sendDone(steamGame)
  return { status: 'abort' }
}

/**
 * The inline bridge-bottle creation of installBridgeGame (BLOCKER 1), now
 * run under the install lease. Returns the engine that owns the new bottle,
 * or the InstallResult to stop with.
 */
async function provisionBridgeBottleForInstall(
  steamGame: SteamGameHandle,
  bridgeBottleName: string,
  signal?: AbortSignal,
  opts?: { forceWindowsViaBottle?: boolean }
): Promise<
  | { engine: NonCrossoverEngine | 'crossover'; createdHere: boolean }
  | { result: InstallResult }
> {
  const abortResult = (): { result: InstallResult } => {
    sendGameStatusUpdate(steamGame.deps, {
      appName: steamGame.appId,
      runner: 'steam',
      status: 'done'
    })
    return { result: { status: 'abort' } }
  }
  // G21 (59-36): the bottle-creation stage the Downloads tab and game page
  // render (59-37 maps the context to its label).
  const sendCreatingBottle = () =>
    sendGameStatusUpdate(steamGame.deps, {
      appName: steamGame.appId,
      runner: 'steam',
      status: 'engine-download',
      context: 'creating-bottle'
    })
  logInfo(
    `SteamGame: bridge bottle "${bridgeBottleName}" not yet provisioned for appId ${steamGame.appId} — provisioning inline (BLOCKER 1, no consent dialog needed)`,
    LogPrefix.Steam
  )
  const { decideCreationEngine } = await import('backend/enginewine/decision')
  const { creationDecisionFrom } = await import('./engine/engineDecisionReply')
  const creation = creationDecisionFrom(
    await decideCreationEngine(steamGame.deps, { key: steamGame.appId })
  )
  logInfo(
    `SteamGame: bridge bottle creation engine for appId ${steamGame.appId}: ${creation.kind}${creation.kind === 'pinned' ? ` (${creation.reason})` : ''}`,
    LogPrefix.Steam
  )
  if (signal?.aborted) return abortResult()
  let provisionResult: Awaited<
    ReturnType<typeof bbLifecycle.provisionBridgeBottle>
  >
  let engineUsed: NonCrossoverEngine | 'crossover' = 'crossover'
  if (creation.kind === 'pinned') {
    const engine = await ensureBuiltInEngineForInstall(
      steamGame,
      creation.pin,
      signal
    )
    // 59-REVIEW WR-11: an aborted download (quit, or the install cancelled)
    // must stop here; wineboot after quit breaks the sidecar exit contract.
    if ('status' in engine) return { result: engine }
    engineUsed = engine
    if (signal?.aborted) return abortResult()
    sendCreatingBottle()
    provisionResult = await bbLifecycle.provisionBridgeBottle(steamGame.deps, {
      bottleName: bridgeBottleName,
      fallbackEngine: engine,
      fallbackPinId: creation.pin.id,
      signal
    })
  } else {
    sendCreatingBottle()
    provisionResult = await bbLifecycle.provisionBridgeBottle(steamGame.deps, {
      bottleName: bridgeBottleName,
      createTimeoutMs: creation.createTimeoutMs,
      signal
    })
    if (provisionResult.errorCode === bottle.PROVISION_ABORTED) {
      return abortResult()
    }
    if (
      provisionResult.errorCode === bottle.CROSSOVER_CREATE_TIMEOUT ||
      provisionResult.errorCode === bottle.CROSSOVER_MISSING ||
      // 59-REVIEW WR-02 / D-09: a failed create is a broken CrossOver too.
      provisionResult.errorCode === bottle.CROSSOVER_CREATE_FAILED
    ) {
      // D-12 (59-01 create_under_expiry): cxbottle --create can hang or
      // fail under an expired/broken CrossOver, and CrossOver can vanish
      // after the gate. Create the same bottle with the built-in engine.
      logWarning(
        `SteamGame: CrossOver bottle creation for appId ${steamGame.appId} returned ${provisionResult.errorCode} — creating with the built-in engine`,
        LogPrefix.Steam
      )
      const { ENGINE_PINS } = await import('backend/enginewine/twin')
      const engine = await ensureBuiltInEngineForInstall(
        steamGame,
        ENGINE_PINS.current,
        signal
      )
      // 59-REVIEW WR-11: see above.
      if ('status' in engine) return { result: engine }
      engineUsed = engine
      if (signal?.aborted) return abortResult()
      sendCreatingBottle()
      provisionResult = await bbLifecycle.provisionBridgeBottle(
        steamGame.deps,
        {
          bottleName: bridgeBottleName,
          fallbackEngine: engine,
          fallbackPinId: ENGINE_PINS.current.id,
          signal
        }
      )
    }
  }
  if (provisionResult.errorCode === bottle.PROVISION_ABORTED)
    return abortResult()
  if (provisionResult.status !== 'done') {
    logWarning(
      `SteamGame: bridge bottle provisioning failed for appId ${steamGame.appId}: ${provisionResult.error}`,
      LogPrefix.Steam
    )
    await markBridgeFailedThisSession(steamGame.deps, steamGame.appId)
    sendGameStatusUpdate(steamGame.deps, {
      appName: steamGame.appId,
      runner: 'steam',
      status: 'done'
    })
    steamGame.deps.sendFrontendMessage('steamBridgeSetupRequired', {
      appName: steamGame.appId,
      reason: 'bridge-bottle-provision-failed',
      fallbackAvailable: true,
      ...(opts?.forceWindowsViaBottle
        ? { forceWindowsViaBottle: true as const }
        : {})
    })
    return { result: { status: 'done', deferredToSetup: true } }
  }
  // G1 (59-22) / G21 (59-36): the creating-bottle stage precedes both
  // engines and nothing else replaces it, so hand the state back to
  // installing whatever engine was used.
  sendGameStatusUpdate(steamGame.deps, {
    appName: steamGame.appId,
    runner: 'steam',
    status: 'installing'
  })
  return {
    engine: engineUsed,
    createdHere: provisionResult.createdHere === true
  }
}

/**
 * The composed bridge bottle settings for a CrossOver install step (97.3-12): Rust's answer (runner, then engine, then
 * stock CrossOver), the one place that composes them. An answer Rust cannot give skips the wine steps with a fixed reason,
 * as any other missing engine does; an install never fails over it.
 */
async function crossoverInstallSettings(
  steamGame: SteamGameHandle
): Promise<{ settings: GameSettings } | { skipped: string }> {
  const answer = await steambridgeBridgeBottleSettings(
    steamGame.deps,
    steamGame.appId
  ).then(parseBridgeBottleSettingsReply, parseBridgeBottleSettingsReply)
  if (answer === null) return { skipped: 'bridge bottle settings unavailable' }
  return { settings: answer.settings }
}

/**
 * 59-REVIEW CR-02 (D-01/D-04): the settings every install-time wine step
 * uses, from the engine that owns the bottle. null means no usable engine,
 * so the wine steps are skipped (they never fail an install).
 */
export async function resolveInstallEngineSettings(
  steamGame: SteamGameHandle,
  bridgeBottleName: string,
  installEngine: NonCrossoverEngine | 'crossover' | null
): Promise<{ settings: GameSettings } | { skipped: string }> {
  if (installEngine === 'crossover') return crossoverInstallSettings(steamGame)
  if (installEngine !== null) {
    return {
      settings: buildFallbackGameSettings(
        steamGame.deps.paths,
        bridgeBottleName,
        installEngine,
        steamGame.deps.config.getSettings()
      )
    }
  }
  // Bottle already existed: the same decision + preparation as a launch.
  const { decideLaunchEngine } = await import('backend/enginewine/decision')
  const { launchDecisionFrom } = await import('./engine/engineDecisionReply')
  const { prepareBottle } = await import('./engine/prepareBottle')
  const { isNonCrossover } = await import('backend/enginewine/twin')
  const { steamEngineFacts, steamPrepareFacts } =
    await import('./engine/steamEngineDeps')
  const decision = launchDecisionFrom(
    await decideLaunchEngine(steamGame.deps, {
      key: steamGame.appId,
      bottleName: bridgeBottleName,
      ...(await steamEngineFacts(steamGame.deps, steamGame.appId))
    })
  )
  if (decision.kind === 'unavailable') {
    return { skipped: `engine unavailable: ${decision.detail}` }
  }
  if (decision.needsDownload && decision.pin) {
    const engine = await ensureBuiltInEngineForInstall(steamGame, decision.pin)
    if ('status' in engine) return { skipped: 'engine download failed' }
  }
  const sel = decision.selection
  const prep = await prepareBottle(
    {
      paths: steamGame.deps.paths,
      requestRustInvoke: steamGame.deps.requestRustInvoke
    },
    {
      key: steamGame.appId,
      bottleName: bridgeBottleName,
      next: sel,
      crossoverHealthy: decision.preflight?.kind === 'healthy',
      ...(await steamPrepareFacts(steamGame.deps, steamGame.appId, sel)),
      ensurePinEngine: steamGame.restorePinEngine
    }
  )
  if (!prep.ok && prep.reason !== 'dxvk-failed') {
    return { skipped: `${prep.reason}: ${prep.detail}` }
  }
  if (!prep.ok && sel.kind === 'crossover') {
    // CR-03: no redists on CrossOver over DXVK-macOS DLLs.
    return { skipped: `dxvk restore failed: ${prep.detail}` }
  }
  if (isNonCrossover(sel)) {
    return {
      settings: buildFallbackGameSettings(
        steamGame.deps.paths,
        bridgeBottleName,
        sel,
        steamGame.deps.config.getSettings()
      )
    }
  }
  return crossoverInstallSettings(steamGame)
}

/** The category word of a rejection, or `unknown`; never a path (the same reading as `bridgeBottleLifecycle`). */
function rejectionWord(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error)
  return /^[a-z0-9_:-]{1,64}$/i.test(text) ? text : 'unknown'
}

/** The longest `redistSkipped` the op's argument schema takes. */
const REDIST_SKIPPED_MAX = 512

/**
 * The reply for an op that did not answer: a refusal before the flow ran (`steambridge:not-ready`,
 * `steambridge:shutting-down`, `steambridge_install:bad-args`, `steambridge_install:not-macos`, a transport rejection)
 * or the panic word. Rust sent no `done` for a refusal, so this sends the one; for a panic Rust's terminal guard sent it,
 * so this sends none. The app quitting (`steambridge:shutting-down`) ends the install quietly as an abort; every other
 * word is the generic install error with no DRM prefetch.
 */
function installNotAnswered(
  steamGame: SteamGameHandle,
  error: unknown
): BridgeInstallReply {
  const word = rejectionWord(error)
  logWarning(
    `SteamGame: the Rust bridge install did not answer for appId ${steamGame.appId} (${word})`,
    LogPrefix.Steam
  )
  if (word !== 'steambridge_install:panic') sendDone(steamGame)
  return {
    result:
      word === 'steambridge:shutting-down'
        ? { status: 'abort' }
        : parseInstallReply({}).result,
    drmPrefetch: null
  }
}

/**
 * The facts the op's dead-end bottle removals decide on (OD-C), from the one `bridgeRemovalFacts`. A throw falls back to
 * unreadable known installs (`null`, never `[]`), which Rust's guard refuses (Pitfall 4, T-95.2-27): the bottle is then
 * left in place for the user to retry or remove. Shared with the maintenance driver (95.3-14), which sends the same facts
 * to `steambridge_uninstall`.
 */
export function removalFactsFor(
  steamGame: SteamGameHandle
): bbLifecycle.BridgeRemovalFacts & { selfKey: string } {
  const selfKey = knownInstallKey('steam', steamGame.appId)
  try {
    const facts = bbLifecycle.bridgeRemovalFacts(
      steamGame.deps,
      steamGame.appId
    )
    return { ...facts, selfKey: facts.selfKey ?? selfKey }
  } catch (error) {
    logWarning(
      `SteamGame: the removal facts could not be read for appId ${steamGame.appId}, so the install's bottle removal will be refused: ${rejectionWord(error)}`,
      LogPrefix.Steam
    )
    return {
      knownInstalls: null,
      selfKey,
      protectedRoots: [],
      protectedNames: []
    }
  }
}

/**
 * The install itself, over the Rust op: the engine settings (OD-B), the removal facts (OD-C), then one flight joined
 * over a live install of the same app that runs the op, the DRM tail and the owed finish (D-03). A cancel that landed
 * before the op sends one `done` and answers `abort` without calling the op (Pitfall 3).
 */
export async function runBridgeInstallFlight(
  steamGame: SteamGameHandle,
  args: InstallArgs,
  bridgeBottleName: string,
  installEngine: NonCrossoverEngine | 'crossover' | null,
  signal?: AbortSignal
): Promise<InstallResult> {
  const { appId } = steamGame
  // 59-REVIEW CR-01: a cancel that landed during provisioning must stop here.
  if (signal?.aborted) return sendDoneAndAbort(steamGame)

  // 59-REVIEW CR-02, D-01/D-04: the redists run on the engine that owns the bottle, never stock CrossOver on a
  // built-in-engine bottle. The skip never fails the install.
  const redistEngine = await resolveInstallEngineSettings(
    steamGame,
    bridgeBottleName,
    installEngine
  ).catch((error: unknown) => ({ skipped: String(error) }))
  if ('skipped' in redistEngine) {
    logWarning(
      `SteamGame: appId ${appId} install-time shared redists skipped: no usable engine (${redistEngine.skipped})`,
      LogPrefix.Steam
    )
  }
  const opArgs = {
    appId,
    installArgs: { ...args },
    removal: { ...removalFactsFor(steamGame) },
    ...('skipped' in redistEngine
      ? { redistSkipped: redistEngine.skipped.slice(0, REDIST_SKIPPED_MAX) }
      : { bottleSettings: redistEngine.settings })
  }

  // Pitfall 3 (the WR-02 shape): a cancel that landed while the settings and facts were read stops here, synchronously
  // before the flight starts and so before the op is called. The window between this check and Rust registering the op
  // stays open (todo: steam-cancel-before-op-registers-is-lost-in-rust).
  if (signal?.aborted) return sendDoneAndAbort(steamGame)

  return runJoinedInstallFlight(steamGame, signal, async () => {
    let result: InstallResult | undefined
    try {
      const reply = await steambridgeInstall(steamGame.deps, opArgs).then(
        parseBridgeInstallReply,
        (error: unknown) => installNotAnswered(steamGame, error)
      )
      ;({ result } = reply)
      // Quick 261029-e2t: fetch DRM mode's Valve client now, so the first Play only stages the bottle. Rust
      // answers `drmPrefetch` only for a SteamStub exe in `steamclient-layer` mode, and the warm-up is its own op
      // (`steambridge_drm_prefetch`, 97.1-12 D-15). Never fails the install: an error reply or a rejection is one
      // warning and Play retries the downloads.
      if (reply.drmPrefetch) {
        await steambridgeDrmPrefetch(steamGame.deps, {
          appId,
          drmWrapper: reply.drmPrefetch.drmWrapper,
          cegMarkers: reply.drmPrefetch.cegMarkers
        })
          .then(parseDrmPrefetchReply, parseDrmPrefetchReply)
          .then((prefetch) => {
            if (prefetch.status === 'error') {
              logWarning(
                `SteamGame: install-time DRM prefetch stopped for appId ${appId} (${prefetch.step ?? 'no step'})`,
                LogPrefix.Steam
              )
            }
          })
          .catch((error: unknown) => {
            logWarning(
              `SteamGame: install-time DRM prefetch failed for appId ${appId}: ${rejectionWord(error)}`,
              LogPrefix.Steam
            )
          })
      }
      return result
    } finally {
      // Rust's owed finish (the one `done` and the one toast): attempted even if the tail threw. Idempotent, and
      // `sent: false` is the normal answer where nothing was owed (an error, an abort, a dead end).
      const sent = await steambridgeInstallFinish(steamGame.deps, {
        appId
      }).then(parseInstallFinishReply, parseInstallFinishReply)
      if (!sent && result?.status === 'done') {
        logWarning(
          `SteamGame: the owed install finish was not confirmed for appId ${appId}`,
          LogPrefix.Steam
        )
      }
    }
  })
}
