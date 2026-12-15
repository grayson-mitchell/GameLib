/**
 * The bottle-eligible arm of `SteamGame.getSettings()` (D-04, 90.2-23), moved unchanged out of `games.ts` (the 62-06
 * precedent: no behaviour change) so the router's `getSettings` is a branch and one call. Scheduled: `deletedBy: 96`,
 * with the bottle lifecycle it configures.
 *
 * D-11/Phase 17: a confirmed-not-native macOS game resolves the dedicated bottle's GameSettings
 * (getSteamBottleSettings) instead of an empty per-appId GameConfig — launcher.ts's pre-launch checkWineBeforeLaunch
 * (which runs for these games since isNative() is false) must see the bottle's real wineVersion/wineCrossoverBottle,
 * not an empty config.
 *
 * Exit contract: no timers, no handles, no work at import, no module-level mutable state.
 */
import type { GameSettings } from 'common/types'
import type { SteamGameHandle } from '../router/steamGameHandle'
import { readStoredTitleConfig, pickTitleSettings } from '../titleSettings'

// Phase 60: Steam overlay in bridged games (macOS). The per-game override helpers live here since 97.3-14 (the TS
// overlay policy is deleted; the Rust `parse_overlay_override` is the launch-side twin).
export type OverlayOverride = 'automatic' | 'on' | 'off'

export function parseOverlayOverride(value: unknown): OverlayOverride {
  return value === 'on' || value === 'off' ? value : 'automatic'
}

/**
 * The title's stored overlay override (file-read rationale: titleSettings.ts).
 * Unvalidated: pass through parseOverlayOverride.
 */
export function readStoredOverlayOverride(
  appId: string,
  deps: Parameters<typeof readStoredTitleConfig>[1]
): unknown {
  return readStoredTitleConfig(appId, deps)?.steamOverlayOverride
}

/**
 * The bottle's GameSettings with this title's own engine and overlay overrides and title settings merged over them.
 * The caller decides the game is bottle-eligible.
 */
export async function getBottleGameSettings(
  steamGame: Pick<SteamGameHandle, 'appId' | 'deps'>
): Promise<GameSettings> {
  // 59-UAT G11: the engine override is per game and written to this
  // title's GameConfig (where the launch reads it), so the shared bottle
  // settings alone made the Settings screen read it back as Automatic.
  const settings = steamGame.deps.steamBottle.getSteamBottleSettings()
  const title = pickTitleSettings(
    readStoredTitleConfig(steamGame.appId, steamGame.deps)
  )
  const { readSteamEngineOverride } = await import('../engine/steamEngineDeps')
  const override = readSteamEngineOverride(steamGame.deps, steamGame.appId)
  // 60-UAT G3, same split as 59-UAT G11: the overlay override is also
  // written to the title's GameConfig, so merge it back ('on'/'off' only;
  // anything else stays Automatic, T-60-06-01).
  const overlay = parseOverlayOverride(
    readStoredOverlayOverride(steamGame.appId, steamGame.deps)
  )
  const overlayOverride =
    overlay === 'on' || overlay === 'off' ? overlay : undefined
  if (
    typeof override !== 'string' &&
    overlayOverride === undefined &&
    Object.keys(title).length === 0
  ) {
    return settings
  }
  return {
    ...settings,
    ...title,
    ...(typeof override === 'string'
      ? { engineOverride: override, steamEngineOverride: override }
      : {}),
    ...(overlayOverride ? { steamOverlayOverride: overlayOverride } : {})
  }
}
