import type { StatusUpdateDeps } from '../appRuntime'
import type { RustInvokeDeps } from '../host/rustInvokeDeps'
import type { StoreManagers } from 'backend/services/types'
import type { Runner } from 'common/types'
import { isStore } from 'common/storeCapabilities'
import { sendGameStatusUpdate } from '../utils'
import { logDebug, logError, LogPrefix } from '../logger'
import { wineReleasesInfoReady } from '../enginewine/wineManager'
import { RUST_WINE_TOOL_CALL } from 'common/types/sidecarTransport'
import type { GameCommandFacts } from '../services/gameCommandFacts'
import type { IpcRegistry } from './ipcRegistry'

/**
 * The scheduled resolvers of the engine and wine services (Phase 87, D-23).
 *
 * A resolver is the one shape a renderer-facing channel keeps in TypeScript once its work is Rust's: it
 * gathers the inputs only TypeScript holds as `const` declarations, then makes exactly one typed
 * `requestRustInvoke` call and returns it. `engineWineShimSchedule.test.ts` pins that shape, its channel and the
 * phase that deletes each resolver, so none can grow a second call or a branch.
 *
 * One wine resolver remains, `callTool` (87-36). The DXVK toggles and the Winetricks reads and apply are native since
 * 98.1-12, and `getEngineState`, `runWineCommand` and `runWineCommandForGame` since 98.1-13; their facts are gathered
 * in Rust (`src-tauri/src/wine_facts.rs`). `registerEngineWineResolvers` also holds the `releasesInfoReady` listener.
 *
 * `callTool`'s zod entry stays: the sidecar still receives it as a renderer invoke, and the payload is untrusted
 * until the registry validates it.
 */

/**
 * The slice the wine tool resolver reads: the one Rust transport and the facts about a game only TypeScript can read
 * (`services/gameCommandFacts.ts`: the library, the game configs, the Steam bottle markers). It rejects when the
 * library, the game config or a resolver fails.
 */
export interface WineCommandResolverDeps extends RustInvokeDeps {
  gameCommandFacts: (
    runner: Runner,
    appName: string,
    opts: { pendingInstall: boolean; tool?: boolean }
  ) => Promise<GameCommandFacts>
}

/** The slice the resolvers of this file read. */
export interface EngineWineResolverDeps
  extends WineCommandResolverDeps, StatusUpdateDeps {
  ipc: Pick<IpcRegistry, 'handle'>
  /** The GOG manager: the offline-installer check `callTool` runs after a tool. */
  managers: Pick<StoreManagers, 'library'>
}

/** What the renderer's Wine tool buttons send. */
export interface CallToolArgs {
  tool: 'winecfg' | 'runExe'
  exe?: string
  appName: string
  runner: Runner
}

/**
 * The `callTool` channel's wine command: `winecfg` or `runExe` on a game, `wait` false, through the same Rust guards as
 * a wine command on a game. What the TS handler did after it (the GOG offline-installer check, the library push and
 * the final `done` status) is the registration's, below, in the TS order.
 */
export async function callTool(
  deps: WineCommandResolverDeps,
  { tool, exe, appName, runner }: CallToolArgs
): Promise<unknown> {
  const facts = await deps.gameCommandFacts(runner, appName, {
    pendingInstall: false,
    tool: true
  })
  return deps.requestRustInvoke(RUST_WINE_TOOL_CALL, [{ ...facts, tool, exe }])
}

/**
 * Registers every channel this file resolves, once per boot, from `handlers.ts` (pinned by
 * `registrationOncePerBoot.test.ts`). Every channel of the wine tools cluster is registered
 * here, or native, and the cluster's own registration file is gone (87-36): a channel has one owner (D-06).
 */
export function registerEngineWineResolvers(
  deps: EngineWineResolverDeps
): void {
  // `callTool` is void: the Rust call, then the GOG offline-installer check (a modified install is pushed to the
  // library) and the `done` status, which the TS handler ran in this order after its wine command.
  deps.ipc.handle('callTool', async (_event: unknown, ...args: unknown[]) => {
    const toolArgs = args[0] as CallToolArgs
    await callTool(deps, toolArgs)
    const { appName, runner } = toolArgs
    if (isStore(runner, 'gog')) {
      // Check if game was modified by offline installer / wine uninstaller
      await deps.managers.library['gog'].checkForOfflineInstallerChanges(
        appName
      )
      const maybeNewGameInfo = deps.managers.library['gog'].getGameInfo(appName)
      if (maybeNewGameInfo) {
        deps.sendFrontendMessage('pushGameToLibrary', maybeNewGameInfo)
      }
    }
    sendGameStatusUpdate(deps, { appName, runner, status: 'done' })
  })
  // A `releasesInfoReady` event (a wine-release refresh finished) checks the stored lists: a backend event, not an
  // IPC channel, and the sidecar has no other init path that subscribes, so omitting it would silently drop the wine
  // list refresh with nothing failing (T-34.5-16). The check runs in Rust (`wine_releases_info_ready`, 87-20, D-15); a
  // rejected call (the shell refused it, or the transport failed) is logged, never an unhandled rejection.
  deps.appRuntime.events.on('releasesInfoReady', (releasesInfo) => {
    logDebug('Releases info ready, checking wine releases', LogPrefix.Backend)
    wineReleasesInfoReady(deps, releasesInfo).catch((error: unknown) =>
      logError(['Wine releases check failed', error], LogPrefix.WineDownloader)
    )
  })
}
