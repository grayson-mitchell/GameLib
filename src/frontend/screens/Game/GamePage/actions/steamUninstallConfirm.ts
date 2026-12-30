/**
 * Who uninstalls a Steam game, for GameLib's UninstallModal. The box always
 * opens, for every route (quick 261231-g7a): it is where the user chooses
 * whether the game's settings go. On the delegated steam://uninstall route
 * Steam's own dialog asks after it. Which route an install takes also depends
 * on whether Steam runs (Windows and Linux, quick 261228-ue7), and Rust
 * decides it: this file only reads the answer. Fails closed: only a literal
 * `delegated === true` counts as Steam's.
 */
import type { BridgeBottleContents } from 'common/types/steam'
import { hasExactly, parseBottleContents } from './bridgeBottle'

/** A bridge install's bottle and what it holds beyond the game (quick 261231-cdj). */
export type BridgeBottle = { name: string; contents: BridgeBottleContents }

export type SteamDeleteRoute = {
  gamelibDelete: boolean
  delegated: boolean
  bridgeBottle: BridgeBottle | null
}

/** Closed fallback for a failed route query: never delegated. */
export const CLOSED_STEAM_DELETE_ROUTE = {
  gamelibDelete: false,
  delegated: false
}

/** `undefined` for a member that cannot be read, which is not the same as `null`: no bridge bottle. */
function parseBridgeBottle(value: unknown): BridgeBottle | null | undefined {
  if (value === null) return null
  if (!hasExactly(value, ['name', 'contents'])) return undefined
  const contents = parseBottleContents(value.contents)
  return typeof value.name === 'string' && contents
    ? { name: value.name, contents }
    : undefined
}

/**
 * The bridge bottle of a game whose route could not be read. Only macOS has
 * one, its name comes from a numeric app id, and nobody looked into it.
 */
function uncheckedBridgeBottle(appName: string): BridgeBottle | null {
  if (window.platform !== 'darwin' || !/^[0-9]+$/.test(appName)) return null
  return {
    name: `GameLibSteamBridge-${appName}`,
    contents: { found: [], complete: false }
  }
}

/**
 * The one reader of `getSteamDeleteRoute`. It never rejects: a failed query or
 * a reply it cannot read is never delegated, and on macOS its bridge bottle is
 * an unchecked one.
 */
export async function readSteamDeleteRoute(
  appName: string
): Promise<SteamDeleteRoute> {
  // The closed fallback has no `bridgeBottle`, so it reads as an unchecked one.
  const reply: unknown = await window.api
    .getSteamDeleteRoute(appName)
    .catch(() => CLOSED_STEAM_DELETE_ROUTE)
  const route = (
    typeof reply === 'object' && reply !== null
      ? reply
      : CLOSED_STEAM_DELETE_ROUTE
  ) as Record<string, unknown>
  const bridgeBottle = parseBridgeBottle(route.bridgeBottle)
  return {
    gamelibDelete: route.gamelibDelete === true,
    delegated: route.delegated === true,
    bridgeBottle:
      bridgeBottle === undefined ? uncheckedBridgeBottle(appName) : bridgeBottle
  }
}
