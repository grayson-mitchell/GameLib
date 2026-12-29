/**
 * quick 261112-90h (66.3 UAT test 5). Whether an Uninstall must open GameLib's
 * UninstallModal first, from the game page and from the library card.
 *
 * D-05 (no GameLib confirm, Steam's own dialog confirms) holds only for the
 * delegated steam://uninstall route. Bridge, bottle, GameLib-deleted native and
 * unadopted installs are deleted by GameLib itself, so GameLib must confirm
 * them. Which route a native install takes also depends on whether Steam runs
 * (Windows and Linux, quick 261228-ue7), and Rust decides it: this file only
 * reads the answer. Fails closed: only a literal `delegated === true` skips the
 * box.
 */
import { hasCapability } from 'common/storeCapabilities'
import type { Runner } from 'common/types'

export type SteamDeleteRoute = { gamelibDelete: boolean; delegated: boolean }

/** Closed fallback for a failed route query: never delegated, so the modal opens. */
export const CLOSED_STEAM_DELETE_ROUTE: SteamDeleteRoute = {
  gamelibDelete: false,
  delegated: false
}

export function steamUninstallNeedsConfirm(route: unknown): boolean {
  if (typeof route !== 'object' || route === null) return true
  const { delegated, gamelibDelete } = route as Record<string, unknown>
  return !(delegated === true && gamelibDelete !== true)
}

/** A game of a store that uninstalls in GameLib always confirms, unasked. */
export async function uninstallNeedsConfirm(
  appName: string,
  runner: Runner
): Promise<boolean> {
  if (!hasCapability(runner, 'installHandOffToClient')) return true
  const route = await window.api
    .getSteamDeleteRoute(appName)
    .catch(() => CLOSED_STEAM_DELETE_ROUTE)
  return steamUninstallNeedsConfirm(route)
}
