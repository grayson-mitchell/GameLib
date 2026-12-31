/**
 * quick 261231-cdj: the renderer's reading of what a Steam bridge bottle holds beyond its game. The reading is
 * strict and all or nothing: a report that cannot be read whole is no report, and the caller then says that the
 * bottle was not checked, never that nothing was found.
 */
import type { BridgeBottleContents } from 'common/types/steam'

// The scan's own bounds (`bridge_contents.rs`); the lengths are UTF-16 units, as `length` counts.
const FOUND_MAX = 50
const PATH_MAX = 1024

/** Whether `value` is an object with exactly the members `keys`. */
export function hasExactly(
  value: unknown,
  keys: readonly string[]
): value is Record<string, unknown> {
  return (
    typeof value === 'object' &&
    value !== null &&
    !Array.isArray(value) &&
    Object.keys(value).length === keys.length &&
    keys.every((key) => key in value)
  )
}

export function parseBottleContents(
  value: unknown
): BridgeBottleContents | null {
  if (!hasExactly(value, ['found', 'complete'])) return null
  const { found, complete } = value
  if (typeof complete !== 'boolean') return null
  if (!Array.isArray(found) || found.length > FOUND_MAX) return null
  const paths = found.filter(
    (path): path is string =>
      typeof path === 'string' && path.length <= PATH_MAX
  )
  return paths.length === found.length ? { found: paths, complete } : null
}

/**
 * What an uninstall box preselects for a bridge bottle: the bottle goes only when it was checked in full and
 * holds nothing beyond the game. Both boxes use this.
 */
export function deletesBottleByDefault({
  found,
  complete
}: BridgeBottleContents): boolean {
  return complete && found.length === 0
}

// i18n-gate-exempt: the folder of every bridge bottle, a path on disk that reads the same in every language.
const BOTTLES_DIR = '~/Library/Application Support/CrossOver/Bottles'

/**
 * Where a bridge bottle lies on disk. Both engines, CrossOver and the built-in one, make it in this folder
 * (`bottle_dir` in Rust), so a user without CrossOver finds it too.
 */
export function bridgeBottlePath(name: string): string {
  return [BOTTLES_DIR, name].join('/')
}
