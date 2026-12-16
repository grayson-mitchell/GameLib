import type { GameSettings } from 'common/types'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { getLaunchSettings } from 'backend/enginewine/launch'

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/**
 * The settings a launch runs with, from Rust's registry: `stored` with the running launch's engine overlaid, or `stored`
 * itself when `key` is `null` or holds no selection. The reply is checked to be an object, because every caller reads
 * keys from it.
 */
export async function launchSettingsFor(
  deps: RustInvokeDeps,
  key: string | null,
  stored: GameSettings
): Promise<GameSettings> {
  const reply = await getLaunchSettings(deps, key, stored)
  if (!isObject(reply)) {
    throw new Error('engine_launch_settings_get: the answer is not an object')
  }
  return reply as unknown as GameSettings
}
