/**
 * The TypeScript drivers of the bridge maintenance ops (Phase 95.3, 95.3-14): the uninstall, the verify and the update of
 * a bridge game, one driver per op over its Rust channel. Scheduled `deletedBy: 96`, with `bridgeInstallDriver.ts` (OD-A:
 * one channel per op behind a thin driver, the router's answers unchanged). No caller is switched here: 95.3-15 cuts the
 * uninstall over, 95.3-16 the verify and 95.3-17 the update, and each deletes the TypeScript flow it replaces.
 *
 * Rust does the work (`steambridge_uninstall`, `steambridge_verify`, `steambridge_update`): the guarded bottle removal and
 * the owner's observation; the verify and update contexts, estimates, depot jobs and follow-ups, and for an update the
 * one `done` and the toast through the owed finish. What stays TS, and why:
 *
 * - the facts only TS holds: whether the game runs (the bottle monitor phase or a bridge launch in flight), the in-flight
 *   table (`nativeInstallsInFlight`), the removal guard facts from the one `bridgeRemovalFacts` (a read failure sends
 *   `knownInstalls: null`, which the engine guard refuses, so the bottle is left in place), the poll roots and whether the
 *   bridge copy decides `is_installed` for the observation. The bottle is never sent: Rust derives it from the app id;
 * - the engine settings for the redist pass (OD-B), decided before the op (`resolveInstallEngineSettings`) and sent as
 *   `bottleSettings` or, with no usable engine (or a game that runs), as `redistSkipped`;
 * - the abort registration: a live signal the download queue registered is reused, an abort sends `steaminstall_cancel`
 *   fire and forget, and `signal.aborted` is checked synchronously right before the op call. A cancel between that check
 *   and Rust's `track_op` is still lost (todo `2026-12-04-steam-cancel-before-op-registers-is-lost-in-rust`, `ready:
 *   blocked`): the owner kept that window open, and nothing here claims it fixed;
 * - the join over a live run of the same app (an update joins, T-23-12; a verify refuses through `busy`) and the DRM tail
 *   (D-03): Rust answers `drmPrefetch` and TS only asks the prefetch op (`steambridge_drm_prefetch`) to run the downloads, whatever the outcome;
 * - the notices (OD-F): a refusal runs `refuseWithRemovalNotice(.., 'remove-bottle')` and a failure `failUninstall`,
 *   which own the notice and its `seq` (`steampoll_next_notice_seq`), so the frames the frontend dedupes on are unchanged;
 *   the auto-update attempt marker (CR-02) is recorded before an unattended update runs.
 *
 * Log lines name the app id and an outcome word only: no path, no bottle name, no error text from Rust.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type { ExecResult } from 'common/types'
import type { InstallResult } from 'common/types/game_manager'
import { logInfo, logWarning, LogPrefix } from 'backend/logger'
import { sendGameStatusUpdate } from 'backend/utils'
import type { SteamGameHandle } from './router/steamGameHandle'
import { noteAutoUpdateAttempt } from './autoUpdateAttempts'
import { bridgeBottleNameFor } from './bridgeBottle'
import {
  drmWineserverBinDir,
  removalFactsFor,
  resolveInstallEngineSettings
} from './bridgeInstallDriver'
import { runJoinedInstallFlight } from './installFlight'
import { isBridgeAuthoritativeForInstallState } from './library/installRoot'
import { pollRootsFor } from './pollRust/rustSteamPoll'
import { refuseWithRemovalNotice } from './safeSteamRemove'
import { noticeSeq } from './noticeSeq'
import {
  steambridgeDrmPrefetch,
  steambridgeInstallFinish,
  steambridgeSessionPhase,
  steambridgeUninstall,
  steambridgeUpdate,
  steambridgeVerify
} from './session/bridgeShims'
import {
  parseBridgeUninstallReply,
  parseBridgeUpdateReply,
  parseBridgeVerifyReply,
  parseDrmPrefetchReply,
  parseInstallFinishReply,
  parseSessionPhaseReply,
  type BridgeDrmPrefetch,
  type BridgeInstallReply
} from './session/bridgeReplies'
import { parseInstallReply } from './session/installReplies'
import { steaminstallCancel } from './session/installShims'

/** What the op rejects with when the removal ran and the owner's observation did not (the TS observe rejection). */
const OBSERVE_FAILED = 'steambridge_uninstall:observe-failed'

/** What a rejection of the update op carries when it panicked: Rust's terminal guard sent the one `done`. */
const UPDATE_PANIC = 'steambridge_update:panic'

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
 * quick 261108-anw: a delete errored (possibly partially). Push the in-app
 * retry notice and return `failed` so the uninstall callback keeps the app
 * state and sends the single done. The title comes from the raw library Map,
 * not the game info read (its fire-and-forget side effect is forbidden on this
 * path). Relocated here unchanged from `uninstallBottle.ts` (96.3-17), its one
 * caller being the bridge uninstall below.
 */
async function failUninstall(
  steamGame: SteamGameHandle,
  stderr: string
): Promise<ExecResult> {
  const seq = await noticeSeq(steamGame)
  steamGame.deps.sendFrontendMessage('steamRequestNotice', {
    appId: steamGame.appId,
    title:
      steamGame.deps.steamSession.libraryState.library.get(steamGame.appId)
        ?.title ?? '',
    kind: 'uninstall-failed',
    seq
  })
  return { stdout: '', stderr, failed: true }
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
 * True while a launch of the bridge game is live (`steambridge_session_phase`: the Rust session registry's phase, 96.2-18)
 * or a bridge launch is in flight (`isBridgeGameRunning`). An `'unknown'` phase (Rust could not answer) counts as running:
 * verify and update refuse rather than run on a tree a live game may hold (96.2 WR-02).
 */
async function bridgeGameRunning(steamGame: SteamGameHandle): Promise<boolean> {
  const { deps, appId } = steamGame
  // 97.1-12 (D-15): this driver holds Steam appIds only, so `livePhase.ts`'s non-Steam guard has no case here and Rust is
  // asked directly.
  const phase = await steambridgeSessionPhase(deps, { appId }).then(
    parseSessionPhaseReply,
    parseSessionPhaseReply
  )
  return (
    phase !== null ||
    deps.steamSession.gameSession.bridgeLaunchesInFlight.has(appId)
  )
}

/** The one terminal `done` that settles a tile whose update ended on a path Rust did not run. */
function sendDone(steamGame: SteamGameHandle): void {
  sendGameStatusUpdate(steamGame.deps, {
    appName: steamGame.appId,
    runner: 'steam',
    status: 'done'
  })
}

/**
 * What the redist pass is sent: the engine settings it runs on (with a registered DRM runner's bin dir so the pass can
 * end that runner's wineserver) or the reason there is no usable engine. Exactly one of the two is sent (the op's rule).
 * A throw from the decision is a skip reason, never a failed op: the redist pass never fails an update or a verify.
 */
type RedistArgs =
  | { redistSkipped: string }
  | { bottleSettings: object; wineserverBinDir?: string }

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
  const wineserverBinDir = drmWineserverBinDir(steamGame)
  return {
    bottleSettings: engine.settings,
    ...(wineserverBinDir ? { wineserverBinDir } : {})
  }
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
 * The poll roots the observation reads, on the bridge source, with whether the bridge copy decides `is_installed`. A root
 * that cannot be resolved (a non-numeric app id has no per-game bottle, so the bridge root throws) falls back to the
 * roots without it: such an id never reaches an observation, since the removal answers its name guard first.
 */
function observeFactsFor(steamGame: SteamGameHandle) {
  const { deps, appId } = steamGame
  let roots: ReturnType<typeof pollRootsFor>
  try {
    roots = pollRootsFor(deps, appId, 'bridge')
  } catch {
    roots = pollRootsFor(deps, appId, 'native')
  }
  return {
    roots,
    bridgeAuthoritative: isBridgeAuthoritativeForInstallState(deps, appId)
  }
}

/**
 * Uninstalls a bridge game: its own per-game bridge bottle and nothing else (G-95-3), over the Rust op. A removed or absent
 * bottle answers `{ stdout: '', stderr: '' }` (Rust's observation already settled the tile and sent the toast); a refusal
 * runs the removal-refusal notice and answers `refused`; an error runs the uninstall-failed notice and answers `failed`.
 * A rejection naming the observation (`steambridge_uninstall:observe-failed`) is rethrown, as the TS observe rejection
 * was; every other rejection fails the uninstall like an unreadable reply. Never sends a bottle name or a path of the
 * bottle.
 */
export async function driveBridgeUninstall(
  steamGame: SteamGameHandle
): Promise<ExecResult> {
  const { deps, appId } = steamGame
  const reply = await steambridgeUninstall(deps, {
    appId,
    removal: { ...removalFactsFor(steamGame) },
    observe: observeFactsFor(steamGame)
  }).then(parseBridgeUninstallReply, (error: unknown) => {
    if (rejectionWord(error) === OBSERVE_FAILED) throw error
    logWarning(
      `SteamGame: the Rust bridge uninstall did not answer for appId ${appId} (${rejectionWord(error)})`,
      LogPrefix.Steam
    )
    return parseBridgeUninstallReply(undefined)
  })
  if (reply.outcome === 'refused') {
    logWarning(
      `SteamGame: the bridge uninstall of appId ${appId} was refused (${reply.reason})`,
      LogPrefix.Steam
    )
    return refuseWithRemovalNotice(
      steamGame,
      {
        outcome: 'refused',
        reason: reply.reason,
        ...(reply.otherKey !== undefined ? { otherKey: reply.otherKey } : {})
      },
      'remove-bottle'
    )
  }
  if (reply.outcome === 'error') {
    logWarning(
      `SteamGame: the bridge uninstall of appId ${appId} failed`,
      LogPrefix.Steam
    )
    return failUninstall(
      steamGame,
      `Failed to remove bridge bottle: ${reply.error}`
    )
  }
  logInfo(
    `SteamGame: the bridge uninstall of appId ${appId} finished (${reply.outcome})`,
    LogPrefix.Steam
  )
  return { stdout: '', stderr: '' }
}

/**
 * Verifies a bridge game over the Rust op. TS keeps the state it owns: it reads `running` (the live launch phase, either
 * monitor's, or a bridge launch in flight) and `busy` (a live `nativeInstallsInFlight` entry, an install or update) and sends both, so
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

/**
 * The reply for an update op that did not answer: a refusal before the flow ran (`steambridge:not-ready`,
 * `steambridge:shutting-down`, `steambridge_update:bad-args`, `steambridge_update:not-macos`, a transport rejection) or
 * the panic word. Rust sent no `done` for a refusal, so this sends the one; for a panic Rust's terminal guard sent it, so
 * this sends none. The app quitting ends the update quietly as an abort; every other word is the generic install error
 * with no DRM prefetch.
 */
function updateNotAnswered(
  steamGame: SteamGameHandle,
  error: unknown
): BridgeInstallReply {
  const word = rejectionWord(error)
  logWarning(
    `SteamGame: the Rust bridge update did not answer for appId ${steamGame.appId} (${word})`,
    LogPrefix.Steam
  )
  if (word !== UPDATE_PANIC) sendDone(steamGame)
  return {
    result:
      word === SHUTTING_DOWN
        ? { status: 'abort' }
        : parseInstallReply({}).result,
    drmPrefetch: null
  }
}

/**
 * Updates a bridge game over the Rust op, with the rules `updateBridgeAnswer` kept: an opt-in DLC change runs with Rust's
 * ids and never unattended; an unattended update records its attempt before the run (CR-02, so every early return is
 * covered); a user update runs as is. A live update of the same app is joined (T-23-12), a run tearing down settles first
 * (T-23-15), and the download queue's live abort signal is reused, not replaced. Inside the flight: the engine settings
 * for the redist pass are decided (a running game decides nothing and is sent as `running`), a cancel that landed during
 * that is answered `abort` with one `done` and no op call, the op runs, then the DRM tail, and the owed finish is sent in
 * a `finally` so it is attempted even if the tail throws (Rust then invalidates the update state and sends the one `done`
 * and the one toast).
 */
export async function driveBridgeUpdate(
  steamGame: SteamGameHandle,
  opts: { unattended: boolean; optInDlc: string[] | null },
  collab: MaintenanceCollaborators = defaultCollaborators
): Promise<InstallResult> {
  const { deps, appId } = steamGame
  const optInDlc = opts.optInDlc
  const unattended = optInDlc === null && opts.unattended
  if (unattended) {
    // CR-02: recorded before the run so every early return or throw is covered.
    noteAutoUpdateAttempt(deps, appId)
  }
  const running = await bridgeGameRunning(steamGame)

  return runJoinedInstallFlight(
    steamGame,
    undefined,
    async () => {
      const redist: RedistArgs = running
        ? { redistSkipped: 'game running' }
        : await redistArgs(steamGame, collab)
      // The WR-02 shape: a cancel that landed while the settings were read stops here, synchronously before the op is
      // called, and Rust sent nothing. The window between this check and Rust registering the op stays open (todo:
      // steam-cancel-before-op-registers-is-lost-in-rust).
      if (deps.aborts.getSignal(appId)?.aborted) {
        sendDone(steamGame)
        return { status: 'abort' }
      }
      let result: InstallResult | undefined
      try {
        const reply = await steambridgeUpdate(deps, {
          appId,
          running,
          unattended,
          optInDlc,
          ...redist
        }).then(parseBridgeUpdateReply, (error: unknown) =>
          updateNotAnswered(steamGame, error)
        )
        ;({ result } = reply)
        await runDrmTail(steamGame, reply.drmPrefetch)
        return result
      } finally {
        // Rust's owed finish (the update state forgotten, the one `done` and the one toast): attempted even if the tail
        // threw. Idempotent, and `sent: false` is the normal answer where nothing was owed (an error, an abort).
        const sent = await steambridgeInstallFinish(deps, { appId }).then(
          parseInstallFinishReply,
          parseInstallFinishReply
        )
        if (!sent && result?.status === 'done') {
          logWarning(
            `SteamGame: the owed update finish was not confirmed for appId ${appId}`,
            LogPrefix.Steam
          )
        }
      }
    },
    { reuseLiveSignal: true }
  )
}
