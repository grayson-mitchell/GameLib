/**
 * Per-game bridge bottle removal. Split out of bottle.ts (Phase 65-09); the create and the discard went with the
 * TS bridge install (98.3-13, both are Rust's). The DRM runner
 * registry stays owned by ./bridgeBottle and is read only through its
 * accessors.
 */
import type { GlobalConfigSlice } from 'backend/config'
import { logError, logInfo, logWarning, LogPrefix } from 'backend/logger'
import type { SteamBottle } from './bottle'
import type { AppPaths } from 'backend/process/context'
import type { ProcessRunner } from 'backend/process/types'
import type { SpawnAsync } from 'backend/spawnAsync'
import { removeBridgeBottle } from 'backend/enginewine/bottles'
import type { RemovalReason, SafetyRequest } from 'common/types/safety'
import { steamSafetyRequest, type SteamSafetyDeps } from './safeSteamRemove'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'

/** The slice every spawning bottle helper receives (66.1 R5). */
type SpawnDeps = {
  spawnAsync: SpawnAsync
  /** The CrossOver Spotlight lookup (mdfind) runs through it (66.2-07). */
  runner: Pick<ProcessRunner, 'run'>
}

/** SpawnDeps plus the persisted wine-bin hint the CrossOver lookup reads (66.3-15). */
type KillBottleDeps = SpawnDeps & {
  /** The path roots the bottle kill reads (66.4-05). */
  paths: Pick<AppPaths, 'userHome'>
  steamBottle: Pick<SteamBottle, 'persistedWineBins'>
  /** The boot's sidecar -> Rust transport: Rust finds CrossOver (87-55, D-04). */
  requestRustInvoke: RustInvokeDeps['requestRustInvoke']
}

/** SpawnDeps plus the config slice the shared-bottle guard reads (66.3-08). */
export type BottleLifecycleDeps = KillBottleDeps & {
  requestRustInvoke: RustInvokeDeps['requestRustInvoke']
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
function protectedBottleNames(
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
