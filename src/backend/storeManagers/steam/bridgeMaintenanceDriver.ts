/**
 * The TypeScript driver of the bridge verify op (Phase 95.3, 95.3-14) over `steambridge_verify`. The uninstall is Rust's
 * alone since 98.2-11 (`uninstall_native.rs`) and the update since 98.3-07 (`orchestrate::run_update`, run by the
 * download queue). Scheduled `deletedBy: 98.3`, with the router's `repair` member.
 *
 * Rust does the work: the verify context, the depot job and the follow-ups. What stays TS, and why:
 *
 * - the facts only TS holds or asks for: whether the game runs (Rust's answer: a bridged session's phase or a launch head
 *   in flight) and the in-flight table (`nativeInstallsInFlight`);
 * - the engine settings for the redist pass (OD-B), decided before the op (`resolveInstallEngineSettings`) and sent as
 *   `bottleSettings` or, with no usable engine (or a game that runs), as `redistSkipped`;
 * - the abort registration: a live signal is reused, an abort sends `steaminstall_cancel` fire and forget, and
 *   `signal.aborted` is checked synchronously right before the op call. A cancel between that check and Rust's `track_op`
 *   is still lost (todo `2026-12-04-steam-cancel-before-op-registers-is-lost-in-rust`, `ready: blocked`): the owner kept
 *   that window open, and nothing here claims it fixed;
 * - the refusal over a live run of the same app (through `busy`) and the DRM tail (D-03): Rust answers `drmPrefetch` and
 *   TS only asks the prefetch op (`steambridge_drm_prefetch`) to run the downloads, whatever the outcome.
 *
 * Log lines name the app id and an outcome word only: no path, no bottle name, no error text from Rust.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type { ExecResult } from 'common/types'
import type { InstallResult } from 'common/types/game_manager'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { SteamGameHandle } from './router/steamGameHandle'
import { bridgeBottleNameFor } from './bridgeBottle'
import { resolveInstallEngineSettings } from './bridgeInstallDriver'
import {
  steambridgeDrmPrefetch,
  steambridgeSessionPhase,
  steambridgeVerify
} from './session/bridgeShims'
import {
  parseBridgeRunningReply,
  parseBridgeVerifyReply,
  parseDrmPrefetchReply,
  type BridgeDrmPrefetch
} from './session/bridgeReplies'
import { steaminstallCancel } from './session/installShims'

/** What a rejection of an op carries when the app is quitting: nothing ran. */
const SHUTTING_DOWN = 'steambridge:shutting-down'

/** The longest `redistSkipped` the op's argument schema takes. */
const REDIST_SKIPPED_MAX = 512

/** The category word of a rejection, or `unknown`; never a path. */
function rejectionWord(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error)
  return /^[a-z0-9_:-]{1,64}$/i.test(text) ? text : 'unknown'
}

/**
 * What a maintenance driver reaches that a test replaces: the engine settings for the redist pass, which decide a launch
 * engine and may prepare a bottle. The default is the install driver's `resolveInstallEngineSettings`.
 */
export interface MaintenanceCollaborators {
  resolveSettings: typeof resolveInstallEngineSettings
}

const defaultCollaborators: MaintenanceCollaborators = {
  resolveSettings: resolveInstallEngineSettings
}

/**
 * True while a launch of the bridge game is live or starting: `steambridge_session_phase` answers the Rust session
 * registry's phase (96.2-18) and whether the Rust launch head is running a Play of the app (97.3 review CR-61). An answer
 * Rust could not give counts as running: verify and update refuse rather than run on a tree a live game may hold (96.2 WR-02).
 */
async function bridgeGameRunning(steamGame: SteamGameHandle): Promise<boolean> {
  const { deps, appId } = steamGame
  // 97.1-12 (D-15): this driver holds Steam appIds only, so `livePhase.ts`'s non-Steam guard has no case here and Rust is
  // asked directly.
  return steambridgeSessionPhase(deps, { appId }).then(
    parseBridgeRunningReply,
    parseBridgeRunningReply
  )
}

/**
 * What the redist pass is sent: the engine settings it runs on or the reason there is no usable engine (Rust reads a
 * registered DRM runner's wineserver from its own registry, 97.3-11). Exactly one of the two is sent (the op's rule).
 * A throw from the decision is a skip reason, never a failed op: the redist pass never fails an update or a verify.
 */
type RedistArgs = { redistSkipped: string } | { bottleSettings: object }

async function redistArgs(
  steamGame: SteamGameHandle,
  collab: MaintenanceCollaborators
): Promise<RedistArgs> {
  const bottle = bridgeBottleNameFor(steamGame.appId)
  if (!bottle) return { redistSkipped: 'no per-game bridge bottle' }
  const engine = await collab
    .resolveSettings(steamGame, bottle, null)
    .catch((error: unknown) => ({ skipped: String(error) }))
  if ('skipped' in engine) {
    logWarning(
      `SteamGame: appId ${steamGame.appId} shared redists skipped: no usable engine (${engine.skipped})`,
      LogPrefix.Steam
    )
    return { redistSkipped: engine.skipped.slice(0, REDIST_SKIPPED_MAX) }
  }
  return { bottleSettings: engine.settings }
}

/** Runs the DRM tail an op's `drmPrefetch` answer asks for. Never fails the op. */
async function runDrmTail(
  steamGame: SteamGameHandle,
  prefetch: BridgeDrmPrefetch
): Promise<void> {
  if (!prefetch) return
  await steambridgeDrmPrefetch(steamGame.deps, {
    appId: steamGame.appId,
    drmWrapper: prefetch.drmWrapper,
    cegMarkers: prefetch.cegMarkers
  })
    .then(parseDrmPrefetchReply, parseDrmPrefetchReply)
    .then((reply) => {
      if (reply.status === 'error') {
        logWarning(
          `SteamGame: the DRM prefetch after a bridge maintenance op stopped for appId ${steamGame.appId} (${reply.step ?? 'no step'})`,
          LogPrefix.Steam
        )
      }
    })
    .catch((error: unknown) => {
      logWarning(
        `SteamGame: the DRM prefetch after a bridge maintenance op failed for appId ${steamGame.appId}: ${rejectionWord(error)}`,
        LogPrefix.Steam
      )
    })
}

/** Registers a cancel listener on a signal: an abort sends `steaminstall_cancel` by app id, never awaited. */
function cancelOnAbort(
  steamGame: SteamGameHandle,
  signal: AbortSignal | undefined
): () => void {
  const onAbort = (): void => {
    void steaminstallCancel(steamGame.deps, steamGame.appId).catch(
      () => undefined
    )
  }
  signal?.addEventListener('abort', onAbort, { once: true })
  return () => signal?.removeEventListener('abort', onAbort)
}

/**
 * Verifies a bridge game over the Rust op. TS keeps the state it owns: it asks Rust for `running` (the live launch phase or
 * a launch head in flight) and `busy` (a live `nativeInstallsInFlight` entry, an install or update) and sends both, so
 * Rust refuses with its copy and no call; a run tearing down settles first (T-23-15); its own run is registered in the
 * in-flight table while it runs (so an auto-update or an install joins it instead of racing on the same tree) and
 * released after; a live abort signal is reused or one is created. The DRM tail runs when Rust answers `drmPrefetch`,
 * whatever the outcome. `verified` answers the report and whether anything was repaired, `cancelled` answers `abort`
 * (a stop is not an error), and `error` throws its text, which the dispatcher's catch turns into the repair failure.
 */
export async function driveBridgeVerify(
  steamGame: SteamGameHandle,
  collab: MaintenanceCollaborators = defaultCollaborators
): Promise<ExecResult> {
  const { deps, appId } = steamGame
  const { nativeInstallsInFlight } = deps.steamSession.gameSession

  // T-23-15: a run tearing down settles first; it never rejects here (its rejection is not this caller's).
  const tearingDown = nativeInstallsInFlight.get(appId)
  if (tearingDown?.aborted) {
    await tearingDown.promise.catch(() => undefined)
  }
  // The phase question awaits Rust (96.2-18), so it is asked before the check and the registration, which stay one step.
  const running = await bridgeGameRunning(steamGame)
  // From here to the registration below there is no await: the check and the registration are one step.
  const live = nativeInstallsInFlight.get(appId)
  const busy = live !== undefined && !live.aborted

  const run = runVerify(steamGame, collab, { running, busy })
  if (busy) {
    // The live run keeps its entry; Rust answers the busy refusal with no call.
    return run
  }
  const entry = {
    promise: run.then(
      (result): InstallResult =>
        result.abort ? { status: 'abort' } : { status: 'done' },
      (error: unknown): InstallResult => ({
        status: 'error',
        error: error instanceof Error ? error.message : String(error)
      })
    ),
    aborted: false
  }
  nativeInstallsInFlight.set(appId, entry)
  const release = (): void => {
    if (nativeInstallsInFlight.get(appId) === entry) {
      nativeInstallsInFlight.delete(appId)
    }
  }
  void entry.promise.then(release, release)
  return run
}

async function runVerify(
  steamGame: SteamGameHandle,
  collab: MaintenanceCollaborators,
  state: { running: boolean; busy: boolean }
): Promise<ExecResult> {
  const { deps, appId } = steamGame
  // A refusal (a running game, a live run) is answered by Rust before any work: no engine decision, no abort wiring.
  const refusing = state.running || state.busy
  const live = deps.aborts.has(appId) ? deps.aborts.getSignal(appId) : undefined
  const reused = !refusing && live?.aborted === false
  const signal = refusing
    ? undefined
    : reused
      ? live
      : deps.aborts.create(appId).signal
  const stopListening = cancelOnAbort(steamGame, signal)
  try {
    const redist: RedistArgs = refusing
      ? { redistSkipped: state.busy ? 'install in flight' : 'game running' }
      : await redistArgs(steamGame, collab)
    // The WR-02 shape: a cancel that landed while the settings were read stops here, synchronously before the call. The
    // window between this check and Rust registering the op stays open (todo: steam-cancel-before-op-registers-is-lost-in-rust).
    if (signal?.aborted) return { stdout: '', stderr: '', abort: true }

    const reply = await steambridgeVerify(deps, {
      appId,
      running: state.running,
      busy: state.busy,
      ...redist
    }).then(parseBridgeVerifyReply, (error: unknown) => {
      // The app quitting is a stop, not a failed verify.
      if (rejectionWord(error) === SHUTTING_DOWN) {
        return { outcome: 'cancelled' as const, drmPrefetch: null }
      }
      return parseBridgeVerifyReply(error)
    })
    await runDrmTail(steamGame, reply.drmPrefetch)

    if (reply.outcome === 'verified') {
      logInfo(
        `SteamGame: the bridge verify of appId ${appId} finished (${reply.repaired ? 'repaired' : 'clean'})`,
        LogPrefix.Steam
      )
      return { stdout: reply.report, stderr: '', repaired: reply.repaired }
    }
    if (reply.outcome === 'cancelled') {
      logInfo(
        `SteamGame: the bridge verify of appId ${appId} was cancelled`,
        LogPrefix.Steam
      )
      return { stdout: '', stderr: '', abort: true }
    }
    logWarning(
      `SteamGame: the bridge verify of appId ${appId} failed`,
      LogPrefix.Steam
    )
    throw new Error(reply.error)
  } finally {
    stopListening()
    if (!reused && signal && deps.aborts.getSignal(appId) === signal) {
      deps.aborts.delete(appId)
    }
  }
}
