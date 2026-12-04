/**
 * The handle the bridge and bottle TS takes in place of the `SteamGame` class (D-04, 90.2-21, RESEARCH H9).
 *
 * The bridge and bottle modules read five members of the game and nothing else: its `appId`, its `deps` (the D-07
 * mirror reads and the shims), the mirror's library entry through `getGameInfo` / `findGameInfo`, and
 * `restorePinEngine`, the engine switch's pin source. `SteamGame` implements it now and the router class implements it
 * from 90.2-24, so deleting `games.ts` changes no bridge file. Each member is typed exactly as `SteamGame` declares it;
 * `deps` is not narrowed here (that is 95..97's work). Do not add a member the bridge does not read (T-90.2-47).
 *
 * Deleted by 97, with the last bridge module that takes it.
 */
import type { GameInfo } from 'common/types'
import type { SteamGameInfo } from 'common/types/steam'
import type { EnginePin, NonCrossoverEngine } from 'common/types/engine'
import type { ManagerDeps } from 'backend/services/types'

export interface SteamGameHandle {
  readonly appId: string
  readonly deps: ManagerDeps
  /** The library mirror's entry, or the `{}` sentinel on a miss (`SteamGame.getGameInfo`). */
  getGameInfo(): GameInfo
  /** The library mirror's entry, or `undefined` on a miss (`SteamGame.findGameInfo`). */
  findGameInfo(): SteamGameInfo | undefined
  /** The engine switch's pin source: downloads the pinned built-in engine, `null` when it cannot. */
  restorePinEngine: (pin: EnginePin) => Promise<NonCrossoverEngine | null>
}
