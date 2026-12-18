/**
 * The environment a game's Wine tool acts on, as the Rust `TargetArg` takes it (Phase 87, 87-35, D-23).
 *
 * Which Wine environment that is (its bottle or prefix, on which engine) is decided in Rust for a non-Steam game
 * (87-56a, D-23): `resolveEngineToolSettings` asks `engine_resolve_tool_settings`, which reads the live launch
 * selection and its overlay from Rust's own registry, so a tool during a live fallback-engine launch acts on the
 * launch's engine. A bottle-runtime store (Steam) goes through the Steam resolver. The Winetricks channels are
 * native since 98.1-12 (`src-tauri/src/wine_facts.rs` ports this module's decision); what stays here serves the wine
 * command and Run EXE facts (`services/gameCommandFacts.ts`) until 98.1-14.
 */
import type { GameSettings, Runner } from 'common/types'
import { hasCapability } from 'common/storeCapabilities'
import type { ToolSettingsResult } from 'common/types/engine'
import { resolveEngineToolSettings } from 'backend/enginewine/toolSettings'
import type { SteamWineToolsSource } from 'backend/storeManagers/steam/bridgeWineTools'
import type { ManagerDeps } from './types'

/**
 * What the tool-target resolver reads (87-56c, replacing the engine services' source): the Steam Wine-tool slice and
 * the library, which names a non-Steam game's runner and settings. A tool's environment itself is Rust's.
 */
export type ToolTargetSource = SteamWineToolsSource &
  Pick<ManagerDeps, 'libraryManagers'>

/** What Rust's `TargetArg` takes: the game and exactly one of the tool settings or the reason there are none. */
export type WinetricksTarget =
  | { runner: Runner; appName: string; settings: GameSettings }
  | { runner: Runner; appName: string; unavailable: string }

const UNAVAILABLE_REASONS: readonly string[] = [
  'bottle-not-created',
  'no-engine',
  'invalid-prefix',
  'not-own-bottle'
]

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/**
 * Narrows what `engine_resolve_tool_settings` answered to a {@link ToolSettingsResult}. A reply that is not one of the
 * three shapes rejects, as a failure of the TS resolver did, so a caller never hands Rust a made-up environment.
 */
export function toolSettingsResultFrom(reply: unknown): ToolSettingsResult {
  if (isRecord(reply)) {
    if (reply.kind === 'stored' && isRecord(reply.settings)) {
      return {
        kind: 'stored',
        settings: reply.settings as unknown as GameSettings
      }
    }
    if (
      reply.kind === 'engine' &&
      typeof reply.key === 'string' &&
      isRecord(reply.settings)
    ) {
      return {
        kind: 'engine',
        key: reply.key,
        settings: reply.settings as unknown as GameSettings
      }
    }
    if (
      reply.kind === 'unavailable' &&
      typeof reply.reason === 'string' &&
      UNAVAILABLE_REASONS.includes(reply.reason)
    ) {
      return {
        kind: 'unavailable',
        reason: reply.reason as Extract<
          ToolSettingsResult,
          { kind: 'unavailable' }
        >['reason']
      }
    }
  }
  throw new Error('engine_resolve_tool_settings:unexpected-reply')
}

/**
 * Resolves the target for `runner`/`appName`, rejecting when the library, the game config or a resolver fails, so a
 * wine command on a game lets the failure reach the renderer. `ensureBottle` is true when the call is a need that
 * creates the bottle.
 */
export async function resolveToolTarget(
  source: ToolTargetSource,
  runner: Runner,
  appName: string,
  { ensureBottle }: { ensureBottle: boolean }
): Promise<WinetricksTarget> {
  if (hasCapability(runner, 'usesBottleRuntime')) {
    const { resolveSteamWineToolSettings } =
      await import('backend/storeManagers/steam/bridgeWineTools')
    const resolved = await resolveSteamWineToolSettings(source, appName)
    return resolved.kind === 'unavailable'
      ? { runner, appName, unavailable: resolved.reason }
      : { runner, appName, settings: resolved.settings }
  }
  const game = source.libraryManagers[runner].getGame(appName)
  const stored = await game.getSettings()
  // A native title never runs in Wine: its own settings, with no engine to ask.
  if (game.isNative()) return { runner, appName, settings: stored }
  const info = game.getGameInfo()
  // Rust decides from the live selection (the launch's engine) before the stored override (87-56a, D-23).
  const resolved = toolSettingsResultFrom(
    await resolveEngineToolSettings(
      { requestRustInvoke: source.requestRustInvoke },
      {
        runner: info.runner,
        appName: info.app_name,
        platform: info.install?.platform,
        stored,
        ensureBottle
      }
    )
  )
  return resolved.kind === 'unavailable'
    ? { runner, appName, unavailable: resolved.reason }
    : { runner, appName, settings: resolved.settings }
}
