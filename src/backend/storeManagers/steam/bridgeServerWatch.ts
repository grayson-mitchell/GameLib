/**
 * The dead-wineserver watch of a live bridged session (debug headless-exe-dead-wineserver).
 *
 * A bridged game talks to its bottle's wineserver for everything it does (rendering, input, saves). When that server
 * is killed or crashes mid-session, the game exe does not exit: it keeps running headless, with every other process
 * of the bottle, so the bottle process monitor never sees the game go, no exit settle runs, GameLib shows the game as
 * running and Mac Steam keeps announcing "playing" until the user presses Stop (2026-12-06, Gothic 1 Remake,
 * `pkill -9 -f bin/wineserver`). A game with no server cannot render or save, so GameLib ends the session itself: it
 * reaps every Wine process of the bottle (scope `all`), the monitor then sees the game gone and runs the normal exit.
 *
 * The monitor owns the ticks and the debounce (`SessionServerWatch`, `SERVER_GONE_CONFIRM_TICKS`); this module owns
 * what is Wine's: how the server's pid is learned (one Rust `observe` call, which signals nothing) and what ending the
 * session means. It never reaps anything but the game's own per-game bottle, and never a session another path already
 * ended or is preparing.
 */
import { logInfo, LogPrefix } from 'backend/logger'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { bridgeBottleNameFor } from './bridgeBottle'
import {
  reapBottleSurvivors,
  type ReapSurvivorsReply
} from './bridgeBottleReap'
import type { SessionServerWatch } from './bottleProcessMonitor'

/**
 * The pid of the bottle's wineserver among the members `observe` reported, as `ps` prints it. Undefined when there
 * is no server among them, or more than one: a prefix has one live server at a time, so two names a server that is
 * only just ending, and a pid learned from it would be declared gone while the real one runs.
 */
export function wineServerPidOf(
  reply: ReapSurvivorsReply | undefined
): string | undefined {
  const servers = reply?.found.filter((member) => member.name === 'wineserver')
  if (servers?.length !== 1) return undefined
  const pid = servers[0]?.pid
  return typeof pid === 'number' && Number.isInteger(pid) && pid > 1
    ? String(pid)
    : undefined
}

/** What the launch hands the watch about its own session. */
interface BridgeServerWatchArgs {
  deps: RustInvokeDeps
  appId: string
  /** The bottle this launch runs in; the watch exists only when it is exactly the appId's own per-game bottle. */
  bottleName: string
  /**
   * True while this launch's own record stands. Stop, a superseding launch, a wine rejection and the launch deadline
   * all clear or replace it first, and each ends the bottle with its own `wineserver -k`, so a server that went away
   * under one of them is not a dead-server session.
   */
  isCurrentSession: () => boolean
  /** True while a launch of this appId is preparing its bottle (its pre-flight stops and starts servers). */
  launchInFlight: () => boolean
}

/**
 * The watch for one bridged launch, or undefined for any bottle that is not exactly this appId's own per-game bottle
 * (a shared bottle holds other games' processes, which a reap with scope `all` would end).
 */
export function createBridgeServerWatch(
  args: BridgeServerWatchArgs
): SessionServerWatch | undefined {
  const { deps, appId, bottleName } = args
  const perGame = bridgeBottleNameFor(appId)
  if (!perGame || perGame !== bottleName) return undefined
  return {
    async findServerPid() {
      return wineServerPidOf(
        await reapBottleSurvivors(deps, bottleName, { scope: 'observe' })
      )
    },
    onServerGone(serverPid) {
      if (!args.isCurrentSession() || args.launchInFlight()) return
      logInfo(
        `SteamGame: appId ${appId}: the wineserver of bottle "${bottleName}" (pid ${serverPid}) is gone while the game's processes still run; a game with no server cannot render or save, so ending the session (reaping every Wine process of the bottle)`,
        LogPrefix.Steam
      )
      void reapBottleSurvivors(deps, bottleName, { scope: 'all' })
    }
  }
}
