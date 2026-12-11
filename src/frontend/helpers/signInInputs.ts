import {
  configStore,
  gogConfigStore,
  legendaryConfigStore,
  nileConfigStore,
  steamConfigStore
} from 'frontend/helpers/stores'
import type {
  SignInProbeOutcomeMap,
  SignInSelectorInputs
} from 'common/signInState'

/**
 * Phase 49 D-06 -- the renderer-side collector that feeds
 * `resolveSignInStates` (`common/signInState.ts`).
 *
 * Every renderer surface that needs a sign-in state builds its inputs here
 * and never compares a flag itself. The `loggedIn` gates are exactly the ones
 * the Manage Accounts tiles and `makeLibrary` already use, so
 * `connectedStoresParity.test.ts` stays meaningful:
 *
 *   Epic   Boolean(epicUsername)
 *   GOG    Boolean(gogUsername)
 *   Amazon Boolean(amazonUserId)
 *   Humble Boolean(humbleLoggedIn)
 *   Steam  Boolean(steamUsername)
 *
 * This module is the ONLY renderer reader of the five persisted verdict keys
 * (D-06): `legendaryConfigStore.expired`, `gogConfigStore.expired`,
 * `nileConfigStore.expired`, Humble's `expired` (carried in on `source`
 * because it already lives in `GlobalState`), and
 * `steamConfigStore.credentialsMissing`. Each is read inside
 * `collectSignInInputs` on every call, never cached: the renderer snapshot is
 * kept live by `STORE_CHANGED_CHANNEL`. The flags and the outcome map reach the
 * renderer by different routes since 85-17: the shell relays the outcome push at
 * once and announces a flag only after it has persisted it. So the outcome push
 * normally lands first, and a redraw it causes reads the old flag.
 * `followSignInExpiryFlags` closes that gap (quick 261203-qar): the auth store
 * re-publishes the outcome map when a flag changes, so every surface that
 * redraws on that map reads the new flag.
 */

// Exported on purpose ahead of its first cross-module import: plan 49-01 names
// this as the input shape later phase-49 plans build on (49-03 onward), and
// the Frontend jest project can only reach it through this helper module.
export interface SignInInputSource {
  epicUsername?: string | null
  gogUsername?: string | null
  amazonUserId?: string | null
  humbleLoggedIn?: boolean
  humbleExpired?: boolean
  steamUsername?: string | null
}

/** The four persisted expiry flags this module owns, as booleans (absent is `false`). */
interface StoreExpiryFlags {
  legendary: boolean
  gog: boolean
  nile: boolean
  steam: boolean
}

function readStoreExpiryFlags(): StoreExpiryFlags {
  return {
    legendary: Boolean(legendaryConfigStore.get_nodefault('expired')),
    gog: Boolean(gogConfigStore.get_nodefault('expired')),
    nile: Boolean(nileConfigStore.get_nodefault('expired')),
    // Read at call time, never cached: the backend latches this on a
    // routine library refresh, long after the renderer was constructed.
    steam: Boolean(steamConfigStore.get_nodefault('credentialsMissing'))
  }
}

export function collectSignInInputs(
  source: SignInInputSource,
  outcomes: SignInProbeOutcomeMap
): SignInSelectorInputs {
  const flags = readStoreExpiryFlags()
  return {
    legendary: {
      loggedIn: Boolean(source.epicUsername),
      expiredFlag: flags.legendary,
      outcome: outcomes.legendary
    },
    gog: {
      loggedIn: Boolean(source.gogUsername),
      expiredFlag: flags.gog,
      outcome: outcomes.gog
    },
    nile: {
      loggedIn: Boolean(source.amazonUserId),
      expiredFlag: flags.nile,
      outcome: outcomes.nile
    },
    humble: {
      loggedIn: Boolean(source.humbleLoggedIn),
      expiredFlag: Boolean(source.humbleExpired),
      outcome: outcomes.humble
    },
    steam: {
      loggedIn: Boolean(source.steamUsername),
      expiredFlag: flags.steam,
      outcome: outcomes.steam
    }
  }
}

/**
 * Quick 261203-qar: calls `onFlagChange` when one of the four persisted expiry
 * flags changes in the renderer's store snapshot: `legendaryConfigStore.expired`,
 * `gogConfigStore.expired`, `nileConfigStore.expired` and
 * `steamConfigStore.credentialsMissing`.
 *
 * The values are compared as booleans with the last ones seen (seeded at call
 * time, so register after the snapshot is hydrated), and the callback runs once
 * per real change. An absent key and `false` are the same, and other writes to
 * these stores (tokens, `userData`) or a repeated value call nothing.
 *
 * Humble is not followed: its flag reaches the renderer on `source` from auth
 * state, in its own push, so a redraw already follows it.
 *
 * Returns a function that unsubscribes all four listeners.
 */
export function followSignInExpiryFlags(onFlagChange: () => void): () => void {
  let seen = readStoreExpiryFlags()
  const onChange = () => {
    const next = readStoreExpiryFlags()
    if (
      next.legendary === seen.legendary &&
      next.gog === seen.gog &&
      next.nile === seen.nile &&
      next.steam === seen.steam
    ) {
      return
    }
    seen = next
    onFlagChange()
  }
  const disposers = [
    legendaryConfigStore.onChange(onChange),
    gogConfigStore.onChange(onChange),
    nileConfigStore.onChange(onChange),
    steamConfigStore.onChange(onChange)
  ]
  return () => {
    for (const dispose of disposers) dispose()
  }
}

/**
 * The five persisted identity values the sign-in identity resync reads
 * (`resyncSignInIdentityFromStores`), in a fixed order: Epic's display name,
 * GOG's username, Amazon's user id and name, Steam's username. All are plain
 * strings or `undefined`, so two reads compare with `===`.
 */
function readStoreIdentity(): readonly (string | undefined)[] {
  return [
    configStore.get_nodefault('userInfo.displayName'),
    gogConfigStore.get_nodefault('userData.username'),
    nileConfigStore.get_nodefault('userData.user_id'),
    nileConfigStore.get_nodefault('userData.name'),
    steamConfigStore.get_nodefault('userData')?.username
  ]
}

/**
 * debug/store-login-no-library-refresh: calls `onIdentityChange` when one of
 * the five persisted identity values changes in the renderer's store snapshot.
 *
 * The values are compared with the last ones seen (seeded at call time, so
 * register after the snapshot is hydrated) and the callback runs once per real
 * change, so the many other writes to `configStore` (settings) and the other
 * stores (tokens, expiry flags) call nothing.
 *
 * Humble is not followed: its identity reaches the renderer in its own push.
 *
 * Returns a function that unsubscribes all four listeners.
 */
export function followSignInIdentity(onIdentityChange: () => void): () => void {
  let seen = readStoreIdentity()
  const onChange = () => {
    const next = readStoreIdentity()
    if (next.every((value, i) => value === seen[i])) return
    seen = next
    onIdentityChange()
  }
  const disposers = [
    configStore.onChange(onChange),
    gogConfigStore.onChange(onChange),
    nileConfigStore.onChange(onChange),
    steamConfigStore.onChange(onChange)
  ]
  return () => {
    for (const dispose of disposers) dispose()
  }
}
