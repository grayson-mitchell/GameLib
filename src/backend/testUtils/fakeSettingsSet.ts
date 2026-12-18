/**
 * The shell's `settings_set` for a test that reads the settings documents back: a global write lands in
 * `config.json` and in the `store/config.json` `settings` mirror, as `gamelib_engine::settings_write` makes
 * it (held to that by the crate's `golden_settings_write.rs`, not here).
 */
import { readFileSync, writeFileSync } from 'fs'

import type { RequestRustInvoke } from 'backend/host'

export function fakeSettingsSet(paths: {
  configPath: string
  mirrorPath: string
}): RequestRustInvoke {
  const set = (path: string, member: string, key: string, value: unknown) => {
    const document = JSON.parse(readFileSync(path, 'utf-8')) as Record<
      string,
      Record<string, unknown>
    >
    document[member] = { ...document[member], [key]: value }
    writeFileSync(path, JSON.stringify(document))
  }
  return (async (_channel: string, args: unknown[]) => {
    const { key, value } = args[0] as { key: string; value: unknown }
    set(paths.configPath, 'defaultSettings', key, value)
    set(paths.mirrorPath, 'settings', key, value)
    return true
  }) as unknown as RequestRustInvoke
}
