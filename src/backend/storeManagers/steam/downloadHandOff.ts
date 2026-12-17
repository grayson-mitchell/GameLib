/**
 * The TypeScript half of the Rust download manager's temporary bridge hand-off (Phase 93, 93-14, D-17; deleted in Phase 98
 * with the bridge drivers).
 *
 * Rust sends `downloadsBridgeRun` for the part of a queued Steam run only this side can do, the listener runs the existing
 * driver for it, and the answer goes back as the `downloads_run_settled` op. Every frame that passes its schema is answered
 * once, whatever its driver did: a throw is an `error` result. `downloadsBridgeCancel` aborts the run through the abort
 * registry the drivers watch, and a cancelled run that did not finish is answered `abort`.
 *
 * Exit contract: no work at import. The only handle is the re-abort timer of a cancelled run, unref'd and cleared when the
 * run ends.
 */
import type { InstallArgs } from 'common/types'
import type { InstallResult } from 'common/types/game_manager'
import { RUST_DOWNLOADS_RUN_SETTLED } from 'common/types/sidecarTransport'
import {
  sidecarInternalSendArgs,
  type DownloadsBridgeRunFrame
} from 'common/types/ipc/sidecarInternal'
import type { IpcRegistry } from 'backend/sidecar/ipcRegistry'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { ManagerDeps } from 'backend/services/types'
import { logWarning, LogPrefix } from 'backend/logger'
import {
  installBottleOrBridge,
  removeDemotedNativeOrphan,
  settleInstallAnswer
} from './bottleInstallRoute'
import { driveBridgeUpdate } from './bridgeMaintenanceDriver'
import { clearAutoUpdateAttempt } from './autoUpdateAttempts'
import { SteamRouterGame } from './router/steamRouter'

/**
 * How often a cancelled run's abort is repeated until the run ends. The drivers register their abort controller some
 * way into a run, and some replace it with a new one, so a single abort can reach nothing.
 */
const REABORT_INTERVAL_MS = 250

/** What a handed-off run is made of. Production is {@link defaultCollaborators}; a test scripts them. */
export interface HandOffCollaborators {
  game: (appId: string, deps: ManagerDeps) => SteamRouterGame
  removeDemotedNativeOrphan: typeof removeDemotedNativeOrphan
  installBottleOrBridge: typeof installBottleOrBridge
  settleInstallAnswer: typeof settleInstallAnswer
  driveBridgeUpdate: typeof driveBridgeUpdate
  clearAutoUpdateAttempt: typeof clearAutoUpdateAttempt
}

const defaultCollaborators: HandOffCollaborators = {
  game: (appId, deps) => new SteamRouterGame(appId, deps),
  removeDemotedNativeOrphan,
  installBottleOrBridge,
  settleInstallAnswer,
  driveBridgeUpdate,
  clearAutoUpdateAttempt
}

export interface SteamDownloadHandOffDeps {
  /** Read per frame: ManagerDeps is built from the services after the handlers are registered. */
  managerDeps: () => ManagerDeps
  requestRustInvoke: RustInvokeDeps['requestRustInvoke']
}

/** The fixed lines the listener leaves, with nothing from a frame or an error in them. */
const RUN_FRAME_DROPPED =
  'downloadsBridgeRun: dropped a frame that failed its schema'
const CANCEL_FRAME_DROPPED =
  'downloadsBridgeCancel: dropped a frame that failed its schema'
const SETTLE_NOT_TAKEN =
  'downloadsBridgeRun: the shell did not take the settled result of a run'
const STOP_FAILED =
  'downloadsBridgeRun: SteamGame.stop() failed after a handed-off run'

/** The `InstallArgs` of a queue element, picked as the TS download queue picked them. */
function installArgsOf(frame: DownloadsBridgeRunFrame): InstallArgs {
  // The element is the queue's own, validated by the shell before it was queued.
  const params = frame.element.params as unknown as InstallArgs & {
    path?: string
  }
  const {
    path = '',
    installDlcs,
    sdlList = [],
    platformToInstall,
    installLanguage,
    build,
    branch,
    steamForceWindowsViaBottle,
    steamOptInDlc
  } = params
  return {
    path: path.replaceAll("'", ''),
    installDlcs,
    sdlList: sdlList.filter((el) => el !== ''),
    platformToInstall,
    installLanguage,
    build,
    branch,
    steamForceWindowsViaBottle,
    steamOptInDlc
  }
}

async function drive(
  game: SteamRouterGame,
  frame: DownloadsBridgeRunFrame,
  collab: HandOffCollaborators,
  cancelled: () => boolean
): Promise<InstallResult> {
  switch (frame.mode) {
    case 'router':
      // The whole install, orphan removal first.
      return game.install(installArgsOf(frame))
    case 'install': {
      const { answer } = frame
      if (answer.nativeOrphan) await collab.removeDemotedNativeOrphan(game)
      if (cancelled()) return { status: 'abort' }
      return collab.installBottleOrBridge(game, installArgsOf(frame), answer)
    }
    case 'update': {
      const { answer } = frame
      // CR-02, as `SteamRouterGame.update` did: a user update re-arms auto-update for this game.
      if (!answer.unattended)
        collab.clearAutoUpdateAttempt(game.deps, game.appId)
      return collab.driveBridgeUpdate(game, answer)
    }
    case 'settle':
      // Not cancellable: the install is over and the demoted copy is removed whatever it came to.
      return collab.settleInstallAnswer(game, {
        result: frame.answer.result as InstallResult,
        nativeOrphan: true
      })
  }
}

/**
 * Whether the router's Stop follows the driver. It ends a running game as well as a download, so it does not follow an
 * update nobody cancelled (the game may be being played) or a native install that finished (Steam may own the rest of it).
 */
function owesStop(
  frame: DownloadsBridgeRunFrame,
  result: InstallResult,
  cancelled: boolean
): boolean {
  if (cancelled || frame.mode === 'install') return true
  return frame.mode !== 'update' && result.status !== 'done'
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

/**
 * The one `downloads_run_settled` call: a run's answer to the shell. A shell that does not take it (the run ended there
 * first) costs a log line. Exported for its test.
 */
export async function reportDownloadRunSettled(
  rust: RustInvokeDeps,
  runToken: string,
  result: InstallResult
): Promise<void> {
  await rust
    .requestRustInvoke(RUST_DOWNLOADS_RUN_SETTLED, [{ runToken, result }])
    .catch(() => {
      logWarning(SETTLE_NOT_TAKEN, LogPrefix.Steam)
    })
}

/** One run this listener is working on. */
interface LiveRun {
  appId: string
  cancelled: boolean
  reabort?: ReturnType<typeof setInterval>
}

/** Registers the hand-off's two listeners. Called once, at handler registration. */
export function registerSteamDownloadHandOff(
  ipc: Pick<IpcRegistry, 'on'>,
  deps: SteamDownloadHandOffDeps,
  collab: HandOffCollaborators = defaultCollaborators
): void {
  const runs = new Map<string, LiveRun>()

  async function run(frame: DownloadsBridgeRunFrame): Promise<void> {
    const live: LiveRun = {
      appId: frame.element.params.appName,
      cancelled: false
    }
    runs.set(frame.runToken, live)
    let game: SteamRouterGame | undefined
    let result: InstallResult
    try {
      game = collab.game(live.appId, deps.managerDeps())
      result = await drive(game, frame, collab, () => live.cancelled)
    } catch (error) {
      result = { status: 'error', error: errorText(error) }
    }
    clearInterval(live.reabort)
    if (live.cancelled && result.status !== 'done') result = { status: 'abort' }
    if (game && owesStop(frame, result, live.cancelled)) {
      await game.stop(false).catch(() => {
        logWarning(STOP_FAILED, LogPrefix.Steam)
      })
    }
    runs.delete(frame.runToken)
    await reportDownloadRunSettled(deps, frame.runToken, result)
  }

  ipc.on('downloadsBridgeRun', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.downloadsBridgeRun.safeParse(args)
    if (!parsed.success) {
      logWarning(RUN_FRAME_DROPPED, LogPrefix.Steam)
      return
    }
    void run(parsed.data[0])
  })

  ipc.on('downloadsBridgeCancel', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.downloadsBridgeCancel.safeParse(args)
    if (!parsed.success) {
      logWarning(CANCEL_FRAME_DROPPED, LogPrefix.Steam)
      return
    }
    // A run that has already answered, or never was: nothing to abort.
    const live = runs.get(parsed.data[0].runToken)
    if (!live || live.cancelled) return
    live.cancelled = true
    const abort = () =>
      deps.managerDeps().aborts.call(live.appId, { ifMissing: 'info' })
    abort()
    live.reabort = setInterval(() => {
      const { aborts } = deps.managerDeps()
      if (aborts.getSignal(live.appId)?.aborted === false) abort()
    }, REABORT_INTERVAL_MS)
    live.reabort.unref?.()
  })
}
