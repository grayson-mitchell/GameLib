/**
 * Steam adapter for the store-agnostic engine decision (phase 61, D-16, D-08; phase 87, 87-54).
 *
 * The decision itself is Rust's (`enginewine/decision.ts` shims). This module gathers what only the Steam side knows
 * and hands it over as values (research Pattern 2): the stored override, the bridge monitor's phase, the persisted
 * wine-binary hints (`steamEngineFacts`), what the bottle switch needs (`steamPrepareFacts`) and the facts of the
 * engine state (`steamEngineStateFacts`). Nothing here is a callback and no Rust code calls back into it.
 */
import type { AppPaths } from 'backend/process/context'
import type { PrepareBottleCall } from './prepareBottle'
import type { GameSettings } from 'common/types'
import type { EngineSelection, EngineState } from 'common/types/engine'
import type { MonitorPhase } from 'backend/enginewine/decision'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import type { SteamEngineBottle } from '../bottle'
import { bridgeBottleNameFor, findBridgeInstallBottle } from '../bridgeBottle'
import { steamWineToolsBottle } from '../bridgeWineTools'
import { readBridgeVerdict } from '../bridge/bridgeVerdict'
import {
  steambridgeBridgeBottleSettings,
  steambridgeSessionPhase
} from '../session/bridgeShims'
import {
  parseBridgeBottleSettingsReply,
  parseSessionPhaseReply
} from '../session/bridgeReplies'
import type { SteamStoresDeps } from '../library/installRoot'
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

/**
 * The engine decision's `monitorPhase` for `appId`: the live phase, else `null`. An `'unknown'` reading (Rust could not
 * answer the phase query) is passed as `'running'`: the engine refuses a switch and spares a kill when `monitorPhase` is
 * set, and a game that may be running must get exactly that (96.2 WR-02, fail closed).
 */
async function guardedMonitorPhase(
  services: RustInvokeDeps,
  appId: string
): Promise<MonitorPhase | null> {
  // 97.1-12 (D-15): the caller holds Steam appIds only (every caller passes a `SteamGameHandle`'s), so `livePhase.ts`'s
  // non-Steam guard has no case here and Rust is asked directly.
  const phase = await steambridgeSessionPhase(services, { appId }).then(
    parseSessionPhaseReply,
    parseSessionPhaseReply
  )
  return phase === 'unknown' ? 'running' : phase
}

/**
 * The facts the Rust engine decision takes as values (87-54, D-03): what the TS decision's deps held as callbacks.
 * `override` is the title's stored override unvalidated (Rust parses the closed grammar), `monitorPhase` the live launch
 * phase for the title now (`steambridge_session_phase`: the Rust session registry's), and `hintWineBins` the persisted wine binaries the CrossOver lookup starts from.
 * The field names are the request's, so a caller spreads them next to its own `key` and `bottleName`.
 */
export interface SteamEngineFacts {
  override: unknown
  monitorPhase: MonitorPhase | null
  hintWineBins: string[]
}

export async function steamEngineFacts(
  services: Parameters<typeof readStoredTitleConfig>[1] &
    SteamEngineBottle &
    RustInvokeDeps,
  key: string
): Promise<SteamEngineFacts> {
  return {
    override: readSteamEngineOverride(services, key),
    monitorPhase: await guardedMonitorPhase(services, key),
    hintWineBins: steamWineBinHints(services)
  }
}

/**
 * The wine binaries the bottled Steam config persisted, which the CrossOver lookup starts from. The pre-flight and the
 * missing check of a title with no engine key of its own (the bottled Steam client) take only these, and so do the callers
 * that want only the hints (the phase is a Rust question those never ask, 96.2-18).
 */
function steamWineBinHints(services: {
  steamBottle: Pick<SteamEngineBottle['steamBottle'], 'persistedWineBins'>
}): string[] {
  return services.steamBottle.persistedWineBins()
}

/**
 * The settings a switch to CrossOver restores through (97.3-12): the composed bridge bottle settings Rust answers
 * (`steambridge_bridge_bottle_settings`), in its order: a registered runner's, else a registered non-CrossOver
 * selection's engine, else stock CrossOver. No caller sets the selection to CrossOver first, so nothing here makes the
 * answer CrossOver's: while Rust still holds a pinned or Wine Manager selection for the app, it is that engine's
 * settings. `undefined` when Rust cannot answer (one fixed word logged): the switch
 * then refuses for want of settings rather than restoring under a guess.
 */
async function crossoverRestoreSettings(
  services: RustInvokeDeps,
  appId: string
): Promise<GameSettings | undefined> {
  const answer = await steambridgeBridgeBottleSettings(services, appId).then(
    parseBridgeBottleSettingsReply,
    parseBridgeBottleSettingsReply
  )
  return answer?.settings
}

/**
 * The facts the Rust engine switch takes as values (87-42): what the TS switch's deps held as callbacks.
 * `monitorPhase` (the live launch phase, `steambridge_session_phase`) and `ownBottle` are read now, `crossoverSettings` only when the switch is to CrossOver (the one
 * case that runs a restore through it; it reads whatever selection Rust holds for `appId`, see `crossoverRestoreSettings`), and
 * `fallbackSettings` is the global game settings the DXVK step builds over.
 */
export async function steamPrepareFacts(
  services: RustInvokeDeps & {
    config: { getSettings(): GameSettings }
  },
  appId: string,
  next: EngineSelection
): Promise<
  Pick<
    PrepareBottleCall,
    | 'monitorPhase'
    | 'ownBottle'
    | 'crossoverSettings'
    | 'fallbackSettings'
    | 'ensurePinEngine'
  >
> {
  return {
    monitorPhase: await guardedMonitorPhase(services, appId),
    ownBottle: { name: bridgeBottleNameFor(appId) },
    crossoverSettings:
      next.kind === 'crossover'
        ? await crossoverRestoreSettings(services, appId)
        : undefined,
    fallbackSettings: services.config.getSettings()
  }
}

/**
 * WR-07: whether a persisted verdict means the engine override has no effect.
 * WR-01: a CEG verdict wins regardless of the persisted mode. The install
 * prefetch persists `tcp` for CEG titles (resolveBridgeMode), but a CEG launch
 * is refused, so the override has no effect there. Otherwise a persisted
 * `mode` decides; a title installed before the mode was persisted is resolved
 * from a steamstub scan. Read-only: a page view must not write the verdict
 * store.
 */
export function isDrmModeFromVerdict(
  verdict:
    | { mode?: string; drm?: string; scan?: { drmWrapper?: string } }
    | undefined
): boolean {
  if (!verdict) return false
  if (verdict.drm === 'ceg') return true
  if (verdict.mode !== undefined) return verdict.mode === 'steamclient-layer'
  return verdict.scan?.drmWrapper === 'steamstub'
}

/**
 * The facts of a Steam title's engine state as values (87-52, D-23): what the TS engine state's deps held as callbacks, for the
 * one typed call into Rust's `engine_state_get`. Rust reads the effective engine itself (the stored override, the
 * older `steamEngineOverride` key as the fallback), runs the pre-flight and the notices; TypeScript keeps only what
 * lives in the bridge: the title's install bottle, whether the override and the Wine tools apply to it, and its own
 * bottle name. Read-only, like the rest of a page view.
 */
export interface SteamEngineStateFacts {
  bottle: string | null
  overrideEligible: boolean
  overlayEligible: boolean
  wineToolsEligible: boolean
  prefixKind: NonNullable<EngineState['prefixKind']>
  perGameBottleName: string | null
}

export function steamEngineStateFacts(
  deps: SteamStoresDeps & { paths: Pick<AppPaths, 'userHome'> },
  appId: string
): SteamEngineStateFacts {
  const own = bridgeBottleNameFor(appId)
  const bottle = findBridgeInstallBottle(deps.paths, appId)
  return {
    bottle,
    // An override only applies in the title's own per-game bottle, outside DRM mode.
    overrideEligible:
      bottle === own && !isDrmModeFromVerdict(readBridgeVerdict(deps, appId)),
    // The overlay toggle applies to every bridge title (Phase 60 D-02).
    overlayEligible: true,
    // isMac true: getEngineState already returns null off macOS (quick 261110-vi4).
    wineToolsEligible:
      bottle !== null &&
      bottle ===
        steamWineToolsBottle(appId, {
          isMac: true,
          ownBottleName: bridgeBottleNameFor,
          findInstallBottle: (id) => findBridgeInstallBottle(deps.paths, id)
        }),
    prefixKind: 'bottle',
    perGameBottleName: own
  }
}
