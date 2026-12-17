/**
 * The TypeScript half of the Rust download manager's temporary bridge hand-off (Phase 93, 93-14, D-17; deleted in Phase 98
 * with the bridge drivers).
 *
 * Rust sends `downloadsBridgeRun` for the part of a queued Steam run only this side can do, the listener runs the existing
 * driver for it, and the answer goes back as the `downloads_run_settled` op. Every frame that passes its schema is answered
 * once, whatever its driver did: a throw is an `error` result.
 *
 * Exit contract: no work at import and no handle kept.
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
  removeDemotedNativeOrphan
} from './bottleInstallRoute'
import { SteamRouterGame } from './router/steamRouter'

/** What a handed-off run is made of. Production is {@link defaultCollaborators}; a test scripts them. */
export interface HandOffCollaborators {
  game: (appId: string, deps: ManagerDeps) => SteamRouterGame
  removeDemotedNativeOrphan: typeof removeDemotedNativeOrphan
  installBottleOrBridge: typeof installBottleOrBridge
}

const defaultCollaborators: HandOffCollaborators = {
  game: (appId, deps) => new SteamRouterGame(appId, deps),
  removeDemotedNativeOrphan,
  installBottleOrBridge
}

export interface SteamDownloadHandOffDeps {
  /** Read per frame: ManagerDeps is built from the services after the handlers are registered. */
  managerDeps: () => ManagerDeps
  requestRustInvoke: RustInvokeDeps['requestRustInvoke']
}

/** The fixed lines the listener leaves, with nothing from a frame or an error in them. */
const RUN_FRAME_DROPPED =
  'downloadsBridgeRun: dropped a frame that failed its schema'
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
  collab: HandOffCollaborators
): Promise<InstallResult> {
  switch (frame.mode) {
    case 'install': {
      const { answer } = frame
      if (answer.nativeOrphan) await collab.removeDemotedNativeOrphan(game)
      return collab.installBottleOrBridge(game, installArgsOf(frame), answer)
    }
    default:
      return { status: 'error', error: `unsupported mode: ${frame.mode}` }
  }
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

/** Registers the hand-off's listener. Called once, at handler registration. */
export function registerSteamDownloadHandOff(
  ipc: Pick<IpcRegistry, 'on'>,
  deps: SteamDownloadHandOffDeps,
  collab: HandOffCollaborators = defaultCollaborators
): void {
  async function run(frame: DownloadsBridgeRunFrame): Promise<void> {
    let game: SteamRouterGame | undefined
    let result: InstallResult
    try {
      game = collab.game(frame.element.params.appName, deps.managerDeps())
      result = await drive(game, frame, collab)
    } catch (error) {
      result = { status: 'error', error: errorText(error) }
    }
    if (game) {
      await game.stop(false).catch(() => {
        logWarning(STOP_FAILED, LogPrefix.Steam)
      })
    }
    await deps
      .requestRustInvoke(RUST_DOWNLOADS_RUN_SETTLED, [
        { runToken: frame.runToken, result }
      ])
      .catch(() => {
        logWarning(SETTLE_NOT_TAKEN, LogPrefix.Steam)
      })
  }

  ipc.on('downloadsBridgeRun', (_event: unknown, ...args: unknown[]) => {
    const parsed = sidecarInternalSendArgs.downloadsBridgeRun.safeParse(args)
    if (!parsed.success) {
      logWarning(RUN_FRAME_DROPPED, LogPrefix.Steam)
      return
    }
    void run(parsed.data[0])
  })
}
