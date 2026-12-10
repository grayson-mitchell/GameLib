/**
 * Per-game bridge bottle lifecycle (provision, stop, end-of-session kill,
 * remove, discard). Split out of bottle.ts (Phase 65-09). The DRM runner
 * registry stays owned by ./bridgeBottle and is read only through its
 * accessors.
 */
import { isAbsolute, relative, resolve } from 'path'
import { existsSync } from 'graceful-fs'
import type { GameSettings, WineInstallation } from 'common/types'
import type { GlobalConfigSlice } from 'backend/config'
import { logError, logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { SteamLaunchRuntime } from './steamLaunchRuntime'
import {
  killBottleWineServer,
  type KillBottleDeps,
  type ProvisionBottleResult
} from './provisionBottle'
import {
  bridgeBottleNameFor,
  crossoverBottlesRoot,
  isBridgeBottleReady
} from './bridgeBottle'
import {
  CROSSOVER_CREATE_FAILED,
  CROSSOVER_CREATE_TIMEOUT,
  CROSSOVER_MISSING,
  CROSSOVER_REQUIRED_MESSAGE,
  PROVISION_ABORTED,
  cxbottleIn,
  type SteamBottle
} from './bottle'
import { DEFAULT_STEAM_BOTTLE_NAME } from './constants'
import type { NonCrossoverEngine } from 'common/types/engine'
import {
  sanitizeBottleName,
  getBottleDir,
  isBottleProvisioned,
  isNonCrossover
} from 'backend/enginewine/twin'
import { createFallbackBottleCancellable } from './engine/fallbackBottleCall'
import {
  killBottleWineServerWith,
  recordCrossoverBottleEngine,
  recordPinnedBottleEngine,
  removeBridgeBottle,
  removeCreatedBottleDir
} from 'backend/enginewine/bottles'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import type { RemovalReason, SafetyRequest } from 'common/types/safety'
import { steamSafetyRequest, type SteamSafetyDeps } from './safeSteamRemove'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import { crossoverBinDir } from './engine/crossoverBinDir'
import { reapBottleSurvivors } from './bridgeBottleReap'
import { steambridgeRedistInstall } from './session/bridgeShims'
import { parseRedistInstallReply } from './session/bridgeReplies'

/**
 * The guard chain shared by removePerGameBridgeBottle and
 * stopPerGameBridgeBottle, so the two cannot drift (quick 261024-urq). Returns
 * the vetted per-game bottle name, or an error string; has no side effect
 * other than logging. `caller` prefixes the log lines.
 */
/** SpawnDeps plus the config slice the shared-bottle guard reads (66.3-08). */
export type BottleLifecycleDeps = KillBottleDeps & {
  requestRustInvoke: RustInvokeDeps['requestRustInvoke']
  steamLaunchRuntime: Pick<SteamLaunchRuntime, 'drmRunners'>
  config: Pick<GlobalConfigSlice, 'getSettings'>
  steamBottle: Pick<SteamBottle, 'configStore' | 'persistedWineBins'>
}

/**
 * BottleLifecycleDeps plus what the Rust removal guard reads (Phase 82, D-11): the transport, every
 * store's library for the cross-store known installs, and the settings and app paths behind the
 * protected roots. Only the removal needs it, so the stop/kill/provision helpers keep the narrower type.
 */
export type BottleRemovalDeps = BottleLifecycleDeps &
  SteamSafetyDeps &
  RustInvokeDeps

function guardPerGameBridgeBottleName(
  deps: Pick<BottleLifecycleDeps, 'config' | 'steamBottle' | 'paths'>,
  appId: string,
  caller: string
): { ok: true; name: string } | { ok: false; error: string } {
  // (1) Only a numeric appId yields a per-game name at all.
  const rawName = bridgeBottleNameFor(appId)
  if (!rawName) {
    logError(
      `${caller}: rejected non-numeric appId "${appId}" (T-17-04 mirror)`,
      LogPrefix.Steam
    )
    return { ok: false, error: `Invalid appId: "${appId}"` }
  }

  // (2) T-17-01 chokepoint — reject unsafe characters/traversal.
  const name = sanitizeBottleName(rawName)
  if (name !== rawName) {
    logError(
      `${caller}: rejected unsafe bottle name "${rawName}" for appId "${appId}" (T-17-01)`,
      LogPrefix.Steam
    )
    return { ok: false, error: `Invalid bottle name: "${rawName}"` }
  }

  // (3) Refuse every non-per-game bottle this function could ever be asked
  // to touch, mirroring provisionBottle's CR-01 guard (D-01).
  const storedPhase17Name = deps.steamBottle
    .configStore()
    .get_nodefault('bottleName')
  const sharedBottle = deps.config.getSettings().wineCrossoverBottle
  const forbidden = new Set<string>([DEFAULT_STEAM_BOTTLE_NAME])
  if (typeof storedPhase17Name === 'string' && storedPhase17Name.trim()) {
    forbidden.add(storedPhase17Name.trim())
  }
  if (typeof sharedBottle === 'string' && sharedBottle.trim()) {
    forbidden.add(sharedBottle.trim())
  }
  if (forbidden.has(name)) {
    logError(
      `${caller}: refusing to remove protected bottle "${name}" for appId "${appId}" (CR-01 mirror)`,
      LogPrefix.Steam
    )
    return {
      ok: false,
      error: `Refusing to remove protected bottle "${name}".`
    }
  }

  // (4) Containment: the resolved bottle dir must sit exactly one segment
  // (== name) below the Bottles root — never above it, never elsewhere.
  const bottlesRoot = crossoverBottlesRoot(deps.paths)
  const relFromRoot = relative(
    resolve(bottlesRoot),
    resolve(getBottleDir(deps.paths, name))
  )
  if (relFromRoot !== name) {
    logError(
      `${caller}: containment check failed for bottle "${name}" (resolved outside the Bottles root)`,
      LogPrefix.Steam
    )
    return {
      ok: false,
      error: `Refusing to remove "${name}": outside the Bottles directory.`
    }
  }

  return { ok: true, name }
}

/**
 * The facts the Rust bridge-bottle removal guard decides on, as TS holds them (OD-C): the cross-store known installs,
 * this game's own key, the protected roots, and the two protected bottle names. The request carries no bottle name and
 * no path; Rust computes the name from the appId.
 */
export interface BridgeRemovalFacts {
  /** `null` when a manager could not be read, which Rust's guard refuses (Pitfall 4); never `[]` for "unknown". */
  knownInstalls: SafetyRequest['knownInstalls']
  selfKey: SafetyRequest['selfKey']
  protectedRoots: string[]
  /** The stored Phase 17 bottle name and the shared GOG/Epic bottle, trimmed, empty ones dropped. */
  protectedNames: string[]
}

/**
 * The one builder of the removal guard facts. `removePerGameBridgeBottle` sends them to `engine_bottle_remove_bridge`,
 * and the install driver (95.2-15) passes the same facts to `steambridge_install` as `removal` (OD-C), so the two can
 * never diverge. An absent `knownInstalls` stays `null`, never `[]` (Pitfall 4): the guard answers `unknown`, which
 * refuses. Reads settings and the managers synchronously; it may throw, so callers wrap it.
 */
export function bridgeRemovalFacts(
  deps: BottleRemovalDeps,
  appId: string
): BridgeRemovalFacts {
  const facts = steamSafetyRequest({ deps, appId }, [])
  return {
    knownInstalls: facts.knownInstalls ?? null,
    selfKey: facts.selfKey,
    protectedRoots: facts.protectedRoots,
    protectedNames: protectedBottleNames(deps)
  }
}

/**
 * The two protected bottle names, as TS holds them: the stored Phase 17 `bottleName` and the shared GOG/Epic
 * `wineCrossoverBottle`, trimmed, empty ones dropped, in that order. The removal facts and the lifecycle facts read this
 * one rule.
 */
export function protectedBottleNames(
  deps: Pick<BottleLifecycleDeps, 'config' | 'steamBottle'>
): string[] {
  const protectedNames: string[] = []
  for (const candidate of [
    deps.steamBottle.configStore().get_nodefault('bottleName'),
    deps.config.getSettings().wineCrossoverBottle
  ]) {
    if (typeof candidate === 'string' && candidate.trim()) {
      protectedNames.push(candidate.trim())
    }
  }
  return protectedNames
}

/**
 * The facts the per-game bottle lifecycle ops decide on, as plain data (96.1 D-06): what the Rust ops take as input and
 * what the oracle records beside each step, so a replay never infers behaviour from an output (RESEARCH Pitfall 1).
 */
export interface BridgeBottleFacts {
  /** The stored Phase 17 bottle name and the shared GOG/Epic bottle, trimmed, empty ones dropped. */
  protectedNames: string[]
  /** The DRM runner's wineserver bin dir, only when a DRM runner is registered for the app; else `null`. */
  drmRunnerBinDir: string | null
  /** The registered non-CrossOver engine's wineserver, else `null` (CrossOver or none registered). */
  registeredWineserverBin: string | null
  /** The persisted CrossOver wineserver hint (bottled-Steam state, filled by TS until 96.3). */
  hintWineBins: ReturnType<SteamBottle['persistedWineBins']>
}

/**
 * The one builder of the lifecycle facts. A pure read: no Rust call, no log, no spawn. An absent fact is `null` or `[]`,
 * never a missing member.
 */
export function bridgeBottleFacts(
  deps: Pick<
    BottleLifecycleDeps,
    'config' | 'steamBottle' | 'steamLaunchRuntime'
  >,
  appId: string
): BridgeBottleFacts {
  const { drmRunners } = deps.steamLaunchRuntime
  const engine = engineSelectionView.get(appId)
  return {
    protectedNames: protectedBottleNames(deps),
    drmRunnerBinDir: drmRunners.getDrmBridgeRunner(appId)
      ? (drmRunners.drmRunnerBinDir(appId) ?? null)
      : null,
    registeredWineserverBin:
      engine && isNonCrossover(engine) ? engine.wineserverBin : null,
    hintWineBins: deps.steamBottle.persistedWineBins()
  }
}

/**
 * Deletes a game's own per-game bridge bottle (`GameLibSteamBridge-<appId>`) on uninstall (quick/261016-u1w D-D,
 * Phase 95.1 STM-03). The removal itself runs in Rust (`engine_bottle_remove_bridge`, the second caller of the one
 * shared removal core): the name rule, the protected set, the Bottles-root containment, the guard before any
 * spawn, the wineserver stop, `cxbottle`, the guard again and the guarded delete are all there. This function only
 * gathers the facts TS holds (the cross-store known installs, this game's key, the protected roots, and the two
 * protected bottle names: the stored Phase 17 bottle name and the shared GOG/Epic bottle) and maps the outcome
 * back to the reply its callers have always read. The request never carries a bottle name or path; Rust computes
 * the name from the appId. It never deletes, spawns or guards by itself, and never throws.
 */
export async function removePerGameBridgeBottle(
  deps: BottleRemovalDeps,
  appId: string
): Promise<
  | { status: 'removed' }
  | { status: 'absent' }
  | { status: 'refused'; reason: RemovalReason; otherKey?: string }
  | { status: 'error'; error: string }
> {
  try {
    const reply = await removeBridgeBottle(deps, {
      appId,
      ...bridgeRemovalFacts(deps, appId)
    })
    const mapped = mapRemoveBridgeReply(appId, reply)
    if (mapped.status === 'removed') {
      logInfo(
        `removePerGameBridgeBottle: removed per-game bridge bottle for appId "${appId}"`,
        LogPrefix.Steam
      )
    }
    return mapped
  } catch (error) {
    logWarning(
      `removePerGameBridgeBottle: the removal call rejected for appId "${appId}" (${rejectionWord(error)})`,
      LogPrefix.Steam
    )
    return { status: 'error', error: UNEXPECTED_REMOVE_REPLY }
  }
}

const UNEXPECTED_REMOVE_REPLY = 'Bottle removal answered unexpectedly'

/** The category word of a rejection, or `unknown`; never a path. */
function rejectionWord(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error)
  return /^[a-z0-9_:-]{1,64}$/i.test(text) ? text : 'unknown'
}

/** Narrows Rust's `engine_bottle_remove_bridge` reply to the reply union the callers read. */
function mapRemoveBridgeReply(
  appId: string,
  reply: unknown
):
  | { status: 'removed' }
  | { status: 'absent' }
  | { status: 'refused'; reason: RemovalReason; otherKey?: string }
  | { status: 'error'; error: string } {
  const unexpected = (why: string) => {
    logWarning(
      `removePerGameBridgeBottle: unexpected reply for appId "${appId}" (${why})`,
      LogPrefix.Steam
    )
    return { status: 'error' as const, error: UNEXPECTED_REMOVE_REPLY }
  }
  if (typeof reply !== 'object' || reply === null) return unexpected('shape')
  const { outcome, reason, otherKey } = reply as {
    outcome?: unknown
    reason?: unknown
    otherKey?: unknown
  }
  switch (outcome) {
    case 'removed':
      return { status: 'removed' }
    case 'absent':
      return { status: 'absent' }
    case 'refused':
      if (typeof reason !== 'string') return unexpected('refused-no-reason')
      return {
        status: 'refused',
        reason: reason as RemovalReason,
        ...(typeof otherKey === 'string' ? { otherKey } : {})
      }
    case 'invalid':
    case 'failed': {
      const word = typeof reason === 'string' ? reason : String(outcome)
      logError(
        `removePerGameBridgeBottle: appId "${appId}" ${outcome} (${word})`,
        LogPrefix.Steam
      )
      return {
        status: 'error',
        error: `Bottle removal for app ${appId} did not complete (${word})`
      }
    }
    default:
      return unexpected(typeof outcome === 'string' ? 'outcome' : 'shape')
  }
}

/**
 * Stop-button counterpart of removePerGameBridgeBottle (quick 261024-urq):
 * `wineserver -k` the game's OWN per-game bridge bottle so a bridge-launched
 * game actually ends. It stops; it never deletes.
 *
 * Per-game-only scope: `wineserver -k` kills every process in a prefix, which
 * is only safe because a `GameLibSteamBridge-<appId>` bottle holds a single
 * game. The target is therefore derived solely from `bridgeBottleNameFor` and
 * passes the same guard chain as removal (numeric appId, sanitize round-trip,
 * forbidden shared/legacy/Steam bottles, Bottles-root containment) before any
 * spawn. The kill reuses killBottleWineServer (WINEPREFIX-scoped, T-17-DoS,
 * best-effort) - no new spawn site. Never throws.
 */
/**
 * `wineserver -k` with an explicit wineserver, through Rust (87-42): the TS shim answers `unknown`, the bridge wants
 * the boolean the TS function resolved.
 */
async function killWith(
  deps: { requestRustInvoke: RustInvokeDeps['requestRustInvoke'] },
  bottleName: string,
  wineserverBin: string,
  extraEnv: Record<string, string>,
  timeoutMs: number
): Promise<boolean> {
  const killed = await killBottleWineServerWith(
    { requestRustInvoke: deps.requestRustInvoke },
    bottleName,
    wineserverBin,
    extraEnv,
    timeoutMs
  )
  // `-k` reaches the bottle's server only; end what a dead server left behind (see killBottleWineServer).
  await reapBottleSurvivors(
    { requestRustInvoke: deps.requestRustInvoke },
    bottleName,
    { scope: 'all' }
  )
  return killed === true
}

/**
 * The one engine dispatch for killing a per-game bottle, in order: DRM runner,
 * registered non-CrossOver engine, the caller's engine hint (59-31 H2), then
 * stock CrossOver (D-10).
 */
async function killForRegisteredEngine(
  deps: KillBottleDeps & {
    requestRustInvoke: RustInvokeDeps['requestRustInvoke']
    steamLaunchRuntime: Pick<SteamLaunchRuntime, 'drmRunners'>
  },
  appId: string,
  name: string,
  timeoutMs?: number,
  engineHint?: { wineserverBin: string }
): Promise<boolean> {
  const { drmRunners } = deps.steamLaunchRuntime
  if (drmRunners.getDrmBridgeRunner(appId)) {
    return killBottleWineServer(
      deps,
      name,
      drmRunners.drmRunnerBinDir(appId),
      timeoutMs
    )
  }
  const engine = engineSelectionView.get(appId)
  if (engine && isNonCrossover(engine)) {
    return killWith(
      deps,
      name,
      engine.wineserverBin,
      { USER: 'crossover' },
      timeoutMs ?? 10000
    )
  }
  if (engineHint) {
    if (
      isAbsolute(engineHint.wineserverBin) &&
      existsSync(engineHint.wineserverBin)
    ) {
      return killWith(
        deps,
        name,
        engineHint.wineserverBin,
        { USER: 'crossover' },
        timeoutMs ?? 10000
      )
    }
    logWarning(
      'endPerGameBridgeBottleSession: ignoring unusable engine wineserver hint',
      LogPrefix.Steam
    )
  }
  return killBottleWineServer(deps, name, undefined, timeoutMs)
}

/**
 * Phase 60 D-04: like endPerGameBridgeBottleSession, but stops with an explicit
 * wineserver bin dir (undefined = stock CrossOver). Used when the registered
 * runner changes after drmLaunchSetup has already cleared the entry, so the stop
 * must use the PREVIOUS runner's own wineserver (RESEARCH Pitfall 2): a clone
 * never joins a stock wineserver or the reverse. Same guards; never throws.
 */
export async function endPerGameBridgeBottleSessionWith(
  deps: BottleLifecycleDeps,
  appId: string,
  bottleName: string | undefined,
  runnerBinDir: string | undefined,
  timeoutMs: number
): Promise<boolean> {
  try {
    if (!bottleName || bottleName !== bridgeBottleNameFor(appId)) return false
    const guard = guardPerGameBridgeBottleName(
      deps,
      appId,
      'endPerGameBridgeBottleSessionWith'
    )
    if (!guard.ok) return false
    const { name } = guard
    if (!existsSync(getBottleDir(deps.paths, name))) return false
    logInfo(
      `endPerGameBridgeBottleSessionWith: wineserver -k for bottle "${name}" (appId ${appId})`,
      LogPrefix.Steam
    )
    return await killBottleWineServer(deps, name, runnerBinDir, timeoutMs)
  } catch (error) {
    logWarning(
      [`endPerGameBridgeBottleSessionWith: failed for appId "${appId}"`, error],
      LogPrefix.Steam
    )
    return false
  }
}

/**
 * Phase 59: stops this appId's per-game bottle with the wineserver of the
 * engine actually running it. Refuses (false, no spawn) when the per-game
 * guard refuses. Never throws.
 */
export async function killBridgeBottleWineServer(
  deps: BottleLifecycleDeps,
  appId: string,
  timeoutMs: number
): Promise<boolean> {
  try {
    const guard = guardPerGameBridgeBottleName(
      deps,
      appId,
      'killBridgeBottleWineServer'
    )
    if (!guard.ok) return false
    return await killForRegisteredEngine(deps, appId, guard.name, timeoutMs)
  } catch (error) {
    logWarning(
      [`killBridgeBottleWineServer: failed for appId "${appId}"`, error],
      LogPrefix.Steam
    )
    return false
  }
}

export async function stopPerGameBridgeBottle(
  deps: BottleLifecycleDeps,
  appId: string
): Promise<
  | { status: 'stopped' }
  | { status: 'absent' }
  | { status: 'refused'; error: string }
> {
  const guard = guardPerGameBridgeBottleName(
    deps,
    appId,
    'stopPerGameBridgeBottle'
  )
  if (!guard.ok) {
    return { status: 'refused', error: guard.error }
  }
  const { name } = guard

  if (!existsSync(getBottleDir(deps.paths, name))) {
    logInfo(
      `stopPerGameBridgeBottle: bottle "${name}" is absent for appId "${appId}", nothing to stop`,
      LogPrefix.Steam
    )
    return { status: 'absent' }
  }

  logInfo(
    `stopPerGameBridgeBottle: wineserver -k for bottle "${name}" (appId ${appId})`,
    LogPrefix.Steam
  )
  // D-11: a registered DRM runner's own wineserver, one runner per bottle.
  await killForRegisteredEngine(deps, appId, name)
  return { status: 'stopped' }
}

/**
 * Quick 261027-nd3: ends the wineserver session of this appId's OWN per-game
 * bridge bottle so a Wine driver change takes effect (and so the game starts a
 * fresh session). Per-game-only for the same reason as stopPerGameBridgeBottle:
 * a shared-bottle game is never killed. Bounded by `timeoutMs`. Never throws;
 * resolves true only when a `wineserver -k` ran to completion.
 */
export async function endPerGameBridgeBottleSession(
  deps: BottleLifecycleDeps,
  appId: string,
  bottleName: string | undefined,
  timeoutMs: number,
  engineHint?: { wineserverBin: string }
): Promise<boolean> {
  try {
    if (!bottleName || bottleName !== bridgeBottleNameFor(appId)) return false
    const guard = guardPerGameBridgeBottleName(
      deps,
      appId,
      'endPerGameBridgeBottleSession'
    )
    if (!guard.ok) return false
    const { name } = guard
    if (!existsSync(getBottleDir(deps.paths, name))) return false
    logInfo(
      `endPerGameBridgeBottleSession: wineserver -k for bottle "${name}" (appId ${appId})`,
      LogPrefix.Steam
    )
    // D-11: a registered DRM runner's own wineserver, one runner per bottle.
    return await killForRegisteredEngine(
      deps,
      appId,
      name,
      timeoutMs,
      engineHint
    )
  } catch (error) {
    logWarning(
      [`endPerGameBridgeBottleSession: failed for appId "${appId}"`, error],
      LogPrefix.Steam
    )
    return false
  }
}

/**
 * Creates a title's own per-game bridge bottle (`bottleName`, D-03) via the same LOCKED
 * cxbottle --create --template win10_64 mechanism provisionBottle() uses
 * above, but — unlike provisionBottle() — this function never downloads or
 * runs any Windows Steam client installer artifact. R6's acceptance bar is a
 * bridge bottle provably free of a Windows Steam client; this function is
 * grep-verifiable as containing no reference to that installer artifact or
 * its download URL constant (Pitfall 1).
 *
 * D-08: CrossOver-only lifecycle. A caller-supplied non-CrossOver
 * wineVersion (GPTK/toolkit/plain Wine) is rejected outright — mirrors the
 * Phase 17/18 non-crossover rejection posture (folded todo
 * steam-bottle-gptk-engine-produces-broken-bottle.md, T-24-09) rather than
 * silently creating a broken bottle.
 *
 * Idempotent: isBridgeBottleReady() (cxbottle.conf existence — the bridge
 * bottle's own readiness signal, distinct from isBottleReady()'s
 * conf-plus-Steam-client check) short-circuits a repeat call.
 *
 * quick/261016-u1w (D-E): `bottleName` is required, with no default. The only
 * caller provisions a per-game bottle on install; no caller provisions a
 * bottle shared between titles.
 */

/**
 * Discard a bottle the caller created in this install (see ProvisionBottleResult.createdHere),
 * already stopped by the post-create kill. Same single-segment-under-Bottles-root guard as
 * removeCreatedBottleDir (T-59-25). Never call for a bottle that pre-existed.
 */
export async function discardNewBridgeBottle(
  deps: RustInvokeDeps,
  bottleName: string
): Promise<void> {
  logInfo(
    `provisionBridgeBottle: discarding newly created bottle "${bottleName}"`,
    LogPrefix.Steam
  )
  await removeCreatedBottleDir(deps, bottleName)
}

export async function provisionBridgeBottle(
  deps: KillBottleDeps & { config: { getSettings(): GameSettings } },
  opts: {
    bottleName: string
    wineVersion?: WineInstallation
    /** Phase 59: create with this engine instead of CrossOver (D-01). */
    fallbackEngine?: NonCrossoverEngine
    /**
     * 76 gap (CR-01): the pin `fallbackEngine` came from; recorded as the
     * bottle's engine marker. Defaults to ENGINE_PINS.current.id.
     */
    fallbackPinId?: string
    /** D-12: hard cap for `cxbottle --create`, in ms. */
    createTimeoutMs?: number
    /** 59-REVIEW CR-01: aborts bottle creation and removes what this call created. */
    signal?: AbortSignal
  }
): Promise<ProvisionBottleResult> {
  const rawName = opts.bottleName
  const bottleName = sanitizeBottleName(rawName)
  const rust: RustInvokeDeps = {
    requestRustInvoke: deps.requestRustInvoke
  }

  // (1) Reject unsafe names before any path/argv construction (T-24-06,
  // the same sanitizeBottleName chokepoint T-17-01 established).
  if (!bottleName) {
    logError(
      `provisionBridgeBottle: rejected unsafe bottle name "${rawName}" (T-24-06)`,
      LogPrefix.Steam
    )
    return { status: 'error', error: `Invalid bottle name: "${rawName}"` }
  }

  // (2) D-08: CrossOver-only. Phase 59 adds a separate, explicit `fallbackEngine`
  // path; a caller-supplied GPTK/toolkit wineVersion is still rejected. Reject a non-CrossOver engine before any side
  // effect — do not silently create a broken GPTK/toolkit bottle (T-24-09).
  if (opts.wineVersion && opts.wineVersion.type !== 'crossover') {
    logError(
      `provisionBridgeBottle: rejected non-CrossOver engine "${opts.wineVersion.type}" for bottle "${bottleName}" (D-08)`,
      LogPrefix.Steam
    )
    return {
      status: 'error',
      error: `The bridge bottle requires a CrossOver engine, got "${opts.wineVersion.type}"`
    }
  }

  // (3) Idempotent short-circuit — bridge bottle already created.
  if (isBridgeBottleReady(deps.paths, bottleName)) {
    return { status: 'done', createdHere: false }
  }

  if (opts.signal?.aborted) {
    return {
      status: 'error',
      errorCode: PROVISION_ABORTED,
      error: 'bottle creation cancelled'
    }
  }

  // Phase 59: an explicit fallback engine creates the bottle itself.
  if (opts.fallbackEngine) {
    // The TS `AbortSignal` ends the Rust creation through its cancel id (steam/engine/fallbackBottleCall.ts).
    const made = (await createFallbackBottleCancellable(rust, {
      bottleName,
      engine: opts.fallbackEngine,
      fallbackSettings: deps.config.getSettings(),
      signal: opts.signal
    })) as ProvisionBottleResult
    if (made.status === 'done') {
      // D-07a: install records the engine it used (the choice is unchanged).
      const { ENGINE_PINS } = await import('backend/enginewine/twin')
      await recordPinnedBottleEngine(
        rust,
        bottleName,
        opts.fallbackPinId ?? ENGINE_PINS.current.id,
        opts.fallbackEngine
      )
    }
    return made
  }

  // (3b) quick 261024-cjq: CrossOver precondition, after the ready
  // short-circuit and before any spawn.
  const binDir = await crossoverBinDir(deps, {
    wineVersion: opts.wineVersion,
    hintWineBins: deps.steamBottle.persistedWineBins()
  })
  if (!binDir) {
    logWarning(
      `provisionBridgeBottle: CrossOver not found, cannot create bridge bottle "${bottleName}"`,
      LogPrefix.Steam
    )
    return {
      status: 'error',
      errorCode: CROSSOVER_MISSING,
      error: CROSSOVER_REQUIRED_MESSAGE
    }
  }

  // (4) CREATE via the SAME locked cxbottle mechanism provisionBottle()
  // uses (argv form only, arguments as discrete words) — win10_64 template.
  const createdHere = !existsSync(getBottleDir(deps.paths, bottleName))
  const abortedCrossOver = async (): Promise<ProvisionBottleResult> => {
    logInfo(
      `provisionBridgeBottle: bottle creation cancelled for "${bottleName}"`,
      LogPrefix.Steam
    )
    await killBottleWineServer(deps, bottleName, binDir, 15_000)
    if (createdHere) await removeCreatedBottleDir(rust, bottleName)
    return {
      status: 'error',
      errorCode: PROVISION_ABORTED,
      error: 'bottle creation cancelled'
    }
  }
  try {
    const createArgv = [
      '--create',
      '--bottle',
      bottleName,
      '--template',
      'win10_64'
    ]
    const { code, stderr } =
      opts.createTimeoutMs !== undefined
        ? await deps.spawnAsync(cxbottleIn(binDir), createArgv, {
            timeout: opts.createTimeoutMs,
            signal: opts.signal
          })
        : await deps.spawnAsync(cxbottleIn(binDir), createArgv, {
            signal: opts.signal
          })
    if (opts.signal?.aborted) return await abortedCrossOver()
    if (code === null && opts.createTimeoutMs !== undefined) {
      logError(
        `provisionBridgeBottle: cxbottle create for "${bottleName}" hit its ${opts.createTimeoutMs} ms cap (D-12)`,
        LogPrefix.Steam
      )
      await killBottleWineServer(deps, bottleName, binDir, 15_000)
      if (createdHere) await removeCreatedBottleDir(rust, bottleName)
      return {
        status: 'error',
        errorCode: CROSSOVER_CREATE_TIMEOUT,
        error: 'CrossOver did not finish creating the bottle'
      }
    }
    if (!isBottleProvisioned(deps.paths, bottleName)) {
      // log-secret-gate-exempt: stderr of cxbottle create (bridge bottle provisioning), not an auth command
      logError(
        [
          'provisionBridgeBottle: cxbottle create did not produce cxbottle.conf for',
          bottleName,
          `(code=${code}):`,
          stderr
        ],
        LogPrefix.Steam
      )
      await killBottleWineServer(deps, bottleName, binDir, 15_000)
      if (createdHere) await removeCreatedBottleDir(rust, bottleName)
      return {
        status: 'error',
        errorCode: CROSSOVER_CREATE_FAILED,
        error: `Failed to create CrossOver bridge bottle "${bottleName}"`
      }
    }
  } catch (error) {
    logError(
      ['provisionBridgeBottle: cxbottle create threw', error],
      LogPrefix.Steam
    )
    if (opts.signal?.aborted) return await abortedCrossOver()
    await killBottleWineServer(deps, bottleName, binDir, 15_000)
    if (createdHere) await removeCreatedBottleDir(rust, bottleName)
    return {
      status: 'error',
      errorCode: CROSSOVER_CREATE_FAILED,
      error: `Failed to create CrossOver bridge bottle "${bottleName}": ${String(error)}`
    }
  }

  // (5) Tooling hygiene (SPEC constraint — avoid cxstart, kill wineserver
  // between runs): best-effort cleanup after creation so a fresh bottle
  // never leaves a wedged wineserver behind. Never fails provisioning.
  await killBottleWineServer(deps, bottleName, binDir)

  // D-07a: record the CrossOver marker so a new bottle never relies on inference.
  await recordCrossoverBottleEngine(rust, bottleName, binDir)

  logInfo(
    `provisionBridgeBottle: bridge bottle "${bottleName}" created (no Windows Steam client installed — R6)`,
    LogPrefix.Steam
  )

  return { status: 'done', createdHere }
}

/**
 * Runs a game's shared redistributable pass in Rust (95.1-17): the one adapter Play, the bridge install and the update
 * follow-ups call. `bottleSettings`'s bottle must be the game's own per-game bridge bottle (Rust refuses any other, the
 * shared bottle included). Q4: a registered DRM runner's bin dir rides along as `wineserverBinDir`, so the engine op
 * can end that runner's wineserver; the shim call itself is built from its parameters only.
 *
 * Never rejects: a rejection, or any reply but `settled` / `skipped`, is logged and the caller carries on, as the TS
 * runner let a launch or an install carry on.
 */
export async function installBridgeSharedRedists(
  deps: Pick<BottleLifecycleDeps, 'requestRustInvoke' | 'steamLaunchRuntime'>,
  appId: string,
  bottleSettings: GameSettings,
  opts?: { allowLogon?: boolean }
): Promise<void> {
  try {
    const { drmRunners } = deps.steamLaunchRuntime
    const wineserverBinDir = drmRunners.getDrmBridgeRunner(appId)
      ? drmRunners.drmRunnerBinDir(appId)
      : undefined
    const reply = parseRedistInstallReply(
      await steambridgeRedistInstall(deps, {
        appId,
        bottleSettings,
        allowLogon: opts?.allowLogon === true,
        ...(wineserverBinDir ? { wineserverBinDir } : {})
      })
    )
    const line = `Steam ${appId}: shared redist step ${reply.status} (${reply.installed.length} installed, ${reply.failed.length} failed)`
    if (reply.status === 'settled' || reply.status === 'skipped') {
      logInfo(line, LogPrefix.Steam)
    } else {
      logWarning(line, LogPrefix.Steam)
    }
  } catch (error) {
    const message = error instanceof Error ? error.message : ''
    const word = message.split(/\s/)[0] || 'failed'
    logWarning(
      `Steam ${appId}: shared redist step failed, launching anyway: ${word}`,
      LogPrefix.Steam
    )
  }
}
