/**
 * The Steam title's stored engine override (phase 61, D-16, D-08). The engine decision and the facts it takes are
 * gathered in Rust: the install's by the bridge orchestrator (98.3), the engine state's by
 * `wine_facts::steam_engine_state_facts` (98.1-13). The one TS reader left is the bottle settings overlay
 * (`bridge/bottleGameSettings.ts`, 98.4).
 */
import { readStoredTitleConfig } from '../titleSettings'

/**
 * 59-UAT G11 / D-08: the title's stored override, read straight from its GameConfig file.
 * `engineOverride` (written by the generic Engine control) wins; the older
 * `steamEngineOverride` is the fallback so existing Steam choices keep working. Unvalidated:
 * callers pass the value through parseEngineOverride. One read of the title's entry serves both keys (87-56a).
 */
export function readSteamEngineOverride(
  deps: Parameters<typeof readStoredTitleConfig>[1],
  appId: string
): unknown {
  const entry = readStoredTitleConfig(appId, deps)
  const generic = entry?.engineOverride
  if (typeof generic === 'string') return generic
  return entry?.steamEngineOverride
}
