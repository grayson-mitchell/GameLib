/**
 * Phase 49 (49-04, R2): `applySignInVerdict` -- the single place the sign-in
 * probe pass writes a verdict.
 *
 *   - `expired` latches the store's persisted flag: `legendaryConfigStore`,
 *     `gogConfigStore` and `nileConfigStore` take `expired`; Steam takes
 *     `steamConfigStore.credentialsMissing`. Humble is not here: its verdict is
 *     Rust's (94-29, D-24), applied by `humble_sign_in_probe`, which also
 *     pushes the cookie-free `humbleAuthState`.
 *   - `healthy` deletes it.
 *   - `unknown` NEVER writes (P1, 260822-vov): "we could not tell" is not
 *     evidence of a signed-out store.
 *
 * Order of checks: a moved session epoch returns `stale` first (T-49-10: a
 * probe that began before a sign-in completed must not re-set `expired` on the
 * fresh session), then `unknown` returns `unchanged`, then write-if-changed.
 * Two identical results therefore set the flag once and emit one renderer
 * state change (`TypeCheckedStoreBackend.set/delete` notify the snapshot); the
 * second `expired` returns `unchanged` with no `set` (R2 idempotency).
 *
 * D-10: this module never touches AppSettings, so a dismiss written while a
 * pass runs cannot be clobbered by it. A source gate in verdict.test.ts pins
 * that for the whole `signInProbe` directory.
 *
 * Logs one line per call: the store and the result label, nothing else.
 *
 * Sidecar exit contract: synchronous -- store writes and one frame write. No
 * timer, watcher, socket or child, so nothing to unref() and no in-flight work.
 * It is only called after a probe has resolved or been bounded by 49-08's
 * `boundedSignInProbe`.
 */
import type { SendFrontendMessage } from 'backend/host/frontendMessage'
import { logInfo, LogPrefix } from 'backend/logger'
import type { Stores } from 'backend/services/types'
import type { SignInProbeOutcome, SignInStore } from 'common/signInState'
import type { SignInEpochs } from './sessionEpoch'

/** The stores whose verdict this module writes: every sign-in store but Humble, whose verdict is Rust's (94-29). */
export type VerdictStore = Exclude<SignInStore, 'humble'>

/**
 * The store family a verdict reads and writes (66.1, R3). `VerdictStore` names are
 * `Stores` keys, so a caller deciding for one store injects only that family.
 */
export interface SignInVerdictDeps<S extends VerdictStore = VerdictStore> {
  stores: Pick<Stores, S>
  /** The boot's shared epoch fence (D-66.3-13); the verdict only reads it. */
  epochs: Pick<SignInEpochs, 'isCurrent'>
  sendFrontendMessage: SendFrontendMessage
}

export type SignInVerdictResult = 'latched' | 'cleared' | 'unchanged' | 'stale'

interface PersistedFlag {
  isSet(): boolean
  latch(): void
  clear(): void
}

/**
 * One accessor per store, resolved lazily so a caller that injected a single
 * family never touches the others. `latch` is only ever called from the
 * `expired` branch of `applySignInVerdict`; `clear` only from the `healthy`
 * branch.
 */
function flagFor<S extends VerdictStore>(
  deps: SignInVerdictDeps<S>,
  store: S
): PersistedFlag {
  // Only `store`'s family is injected for a single-store caller; the lookups
  // below touch nothing else.
  const stores = deps.stores as Pick<Stores, VerdictStore>
  const accessors: Record<VerdictStore, () => PersistedFlag> = {
    legendary: () => flagOver(stores.legendary.legendaryConfigStore, 'expired'),
    gog: () => flagOver(stores.gog.configStore, 'expired'),
    nile: () => flagOver(stores.nile.configStore, 'expired'),
    steam: () => flagOver(stores.steam.configStore, 'credentialsMissing')
  }
  return accessors[store]()
}

function flagOver(
  store: unknown,
  key: 'expired' | 'credentialsMissing'
): PersistedFlag {
  const flagStore = store as {
    get_nodefault(k: string): unknown
    set(k: string, v: boolean): void
    delete(k: string): void
  }
  return {
    isSet: () => flagStore.get_nodefault(key) === true,
    latch: () => flagStore.set(key, true),
    clear: () => flagStore.delete(key)
  }
}

function decide<S extends VerdictStore>(
  deps: SignInVerdictDeps<S>,
  store: S,
  outcome: SignInProbeOutcome,
  epochAtStart: number
): SignInVerdictResult {
  if (!deps.epochs.isCurrent(store, epochAtStart)) {
    return 'stale'
  }
  if (outcome === 'unknown') {
    return 'unchanged'
  }

  const flag = flagFor(deps, store)
  if (outcome === 'expired') {
    if (flag.isSet()) {
      return 'unchanged'
    }
    flag.latch()
    return 'latched'
  }

  // outcome === 'healthy'
  if (!flag.isSet()) {
    return 'unchanged'
  }
  flag.clear()
  return 'cleared'
}

export function applySignInVerdict<S extends VerdictStore>(
  deps: SignInVerdictDeps<S>,
  store: S,
  outcome: SignInProbeOutcome,
  epochAtStart: number
): SignInVerdictResult {
  const result = decide(deps, store, outcome, epochAtStart)
  logInfo(`[signInProbe] ${store} verdict=${result}`, LogPrefix.Backend)
  return result
}
